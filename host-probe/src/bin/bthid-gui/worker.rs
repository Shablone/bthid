use arboard::Clipboard;
use bthid_host_probe::{BthidConnection, DEFAULT_DEVICE_NAME, MouseAction, TargetLayout};
use eframe::egui;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

pub(crate) enum WorkerRequest {
    Connect(TargetLayout),
    SendText(TargetLayout, String),
    SendClipboard(TargetLayout),
    SendKey(TargetLayout, String),
    SendCombo(TargetLayout, Vec<String>, String),
    Mouse(MouseAction),
    Key { down: bool, usage: u8 },
    ReleaseKeys,
}

pub(crate) enum WorkerResponse {
    Status {
        message: String,
        ok: bool,
        mouse: bool,
    },
}

// All BLE I/O runs on this thread so the UI never blocks. `move_in_flight` is cleared
// once a move has been written, which lets the UI queue the next one.
pub(crate) fn spawn(
    egui_ctx: egui::Context,
    move_in_flight: Arc<AtomicBool>,
) -> (mpsc::Sender<WorkerRequest>, mpsc::Receiver<WorkerResponse>) {
    let (request_tx, request_rx) = mpsc::channel();
    let (response_tx, response_rx) = mpsc::channel();
    thread::spawn(move || run(request_rx, response_tx, egui_ctx, move_in_flight));
    (request_tx, response_rx)
}

fn run(
    request_rx: mpsc::Receiver<WorkerRequest>,
    response_tx: mpsc::Sender<WorkerResponse>,
    egui_ctx: egui::Context,
    move_in_flight: Arc<AtomicBool>,
) {
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            let _ = response_tx.send(WorkerResponse::Status {
                message: format!("Error: failed to create async runtime: {error}"),
                ok: false,
                mouse: false,
            });
            egui_ctx.request_repaint();
            return;
        }
    };
    let mut connection: Option<BthidConnection> = None;
    let mut active_layout: Option<TargetLayout> = None;

    while let Ok(request) = request_rx.recv() {
        let started = std::time::Instant::now();
        let mouse = matches!(request, WorkerRequest::Mouse(_));
        let move_request = matches!(request, WorkerRequest::Mouse(MouseAction::Move { .. }));
        let unacked = move_request || matches!(request, WorkerRequest::Key { .. });
        let result = run_request(&runtime, &mut connection, &mut active_layout, request);
        let ok = result.is_ok();
        if move_request {
            move_in_flight.store(false, Ordering::Release);
        }
        if unacked && ok {
            egui_ctx.request_repaint();
            continue;
        }
        let message = match result {
            Ok(message) => message,
            Err(error) => {
                active_layout = None;
                if let Some(old_connection) = connection.take()
                    && let Err(disconnect_error) = runtime.block_on(old_connection.disconnect())
                {
                    format!("Error: {error}; disconnect failed: {disconnect_error}")
                } else {
                    format!("Error: {error}")
                }
            }
        };
        let elapsed = started.elapsed();
        let message = format!("{message} ({:.1}s)", elapsed.as_secs_f64());
        if response_tx
            .send(WorkerResponse::Status { message, ok, mouse })
            .is_err()
        {
            break;
        }
        egui_ctx.request_repaint();
    }
}

fn connected<'a>(
    connection: &'a Option<BthidConnection>,
    reason: &'static str,
) -> Result<&'a BthidConnection, &'static str> {
    connection.as_ref().ok_or(reason)
}

fn ensure_connection<'a>(
    runtime: &tokio::runtime::Runtime,
    connection: &'a mut Option<BthidConnection>,
) -> Result<&'a BthidConnection, Box<dyn std::error::Error>> {
    if connection.is_none() {
        *connection = Some(runtime.block_on(BthidConnection::connect(
            DEFAULT_DEVICE_NAME,
            Duration::from_secs(4),
        ))?);
    }
    connection
        .as_ref()
        .ok_or_else(|| "Connection was not established".into())
}

fn run_request(
    runtime: &tokio::runtime::Runtime,
    connection: &mut Option<BthidConnection>,
    active_layout: &mut Option<TargetLayout>,
    request: WorkerRequest,
) -> Result<String, Box<dyn std::error::Error>> {
    match request {
        WorkerRequest::Mouse(action) => {
            let connection = connected(connection, "Mouse control requires a connection")?;
            match action {
                MouseAction::Move { .. } => runtime
                    .block_on(connection.send_mouse_move_unacked(action))
                    .map(|()| String::new()),
                _ => runtime.block_on(connection.send_mouse(action)),
            }
        }
        WorkerRequest::Key { down, usage } => {
            let connection = connected(connection, "Key passthrough requires a connection")?;
            runtime
                .block_on(connection.send_passthrough_key_unacked(down, usage))
                .map(|()| String::new())
        }
        WorkerRequest::ReleaseKeys => {
            let connection = connected(connection, "Key passthrough requires a connection")?;
            runtime.block_on(connection.release_passthrough_keys())
        }
        request => run_layout_request(runtime, connection, active_layout, request),
    }
}

// Requests that need the target layout, optionally followed by text or a key command.
fn run_layout_request(
    runtime: &tokio::runtime::Runtime,
    connection: &mut Option<BthidConnection>,
    active_layout: &mut Option<TargetLayout>,
    request: WorkerRequest,
) -> Result<String, Box<dyn std::error::Error>> {
    let (layout, text) = match &request {
        WorkerRequest::Connect(layout)
        | WorkerRequest::SendKey(layout, _)
        | WorkerRequest::SendCombo(layout, _, _) => (*layout, None),
        WorkerRequest::SendText(layout, text) => (*layout, Some(text.clone())),
        WorkerRequest::SendClipboard(layout) => (*layout, Some(Clipboard::new()?.get_text()?)),
        WorkerRequest::Mouse(_) | WorkerRequest::Key { .. } | WorkerRequest::ReleaseKeys => {
            return Err("Input request was routed to the layout path".into());
        }
    };

    let connection = ensure_connection(runtime, connection)?;
    let layout_result = if *active_layout == Some(layout) {
        format!("Layout: {}", layout.name())
    } else {
        let response = runtime.block_on(connection.set_layout(layout))?;
        *active_layout = Some(layout);
        response
    };
    let text_result = match text {
        Some(text) => runtime.block_on(connection.send_text(&text))?,
        None => "Connected".to_owned(),
    };

    let result = match request {
        WorkerRequest::SendKey(_, name) => runtime.block_on(connection.send_key(&name))?,
        WorkerRequest::SendCombo(_, modifiers, key) => {
            let modifier_refs: Vec<&str> = modifiers.iter().map(String::as_str).collect();
            runtime.block_on(connection.send_combo(&modifier_refs, &key))?
        }
        _ => text_result,
    };

    Ok(format!("{layout_result}; {result}"))
}
