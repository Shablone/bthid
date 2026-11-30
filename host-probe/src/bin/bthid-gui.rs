use arboard::Clipboard;
use eframe::egui;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use bthid_host_probe::{BthidConnection, DEFAULT_DEVICE_NAME, TargetLayout};

enum WorkerRequest {
    Connect(TargetLayout),
    SendText(TargetLayout, String),
    SendClipboard(TargetLayout),
    SendKey(String),
    SendCombo(Vec<String>, String),
}

enum WorkerResponse {
    Status(String),
}

struct BthidApp {
    layout: TargetLayout,
    text: String,
    status: String,
    busy: bool,
    request_tx: mpsc::Sender<WorkerRequest>,
    response_rx: mpsc::Receiver<WorkerResponse>,
}

impl BthidApp {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let (request_tx, request_rx) = mpsc::channel();
        let (response_tx, response_rx) = mpsc::channel();

        thread::spawn(move || {
            let runtime = match tokio::runtime::Runtime::new() {
                Ok(runtime) => runtime,
                Err(error) => {
                    let _ = response_tx.send(WorkerResponse::Status(format!(
                        "Error: failed to create async runtime: {error}"
                    )));
                    return;
                }
            };
            let mut connection: Option<BthidConnection> = None;
            let mut active_layout: Option<TargetLayout> = None;

            while let Ok(request) = request_rx.recv() {
                let started = std::time::Instant::now();
                let result = run_request(&runtime, &mut connection, &mut active_layout, request);
                let message = match result {
                    Ok(message) => message,
                    Err(error) => format!("Error: {error}"),
                };
                let elapsed = started.elapsed();
                let message = format!("{message} ({:.1}s)", elapsed.as_secs_f64());
                if response_tx.send(WorkerResponse::Status(message)).is_err() {
                    break;
                }
            }
        });

        Self {
            layout: TargetLayout::De,
            text: String::new(),
            status: "Disconnected".to_owned(),
            busy: false,
            request_tx,
            response_rx,
        }
    }

    fn send_request(&self, request: WorkerRequest) {
        let _ = self.request_tx.send(request);
    }
}

fn run_request(
    runtime: &tokio::runtime::Runtime,
    connection: &mut Option<BthidConnection>,
    active_layout: &mut Option<TargetLayout>,
    request: WorkerRequest,
) -> Result<String, Box<dyn std::error::Error>> {
    let (layout, text) = match &request {
        WorkerRequest::Connect(layout) => (*layout, None),
        WorkerRequest::SendText(layout, text) => (*layout, Some(text.clone())),
        WorkerRequest::SendClipboard(layout) => {
            let mut clipboard = Clipboard::new()?;
            (*layout, Some(clipboard.get_text()?))
        }
        WorkerRequest::SendKey(_) => (TargetLayout::Us, None),
        WorkerRequest::SendCombo(_, _) => (TargetLayout::Us, None),
    };

    if connection.is_none() {
        *connection = Some(runtime.block_on(BthidConnection::connect(
            DEFAULT_DEVICE_NAME,
            Duration::from_secs(4),
        ))?);
    }

    let layout_result = match &text {
        Some(_) => {
            if *active_layout == Some(layout) {
                format!("Layout: {}", layout.name())
            } else {
                let response = runtime.block_on(
                    connection
                        .as_ref()
                        .expect("connection was created")
                        .set_layout(layout),
                )?;
                *active_layout = Some(layout);
                response
            }
        }
        None => format!("Layout: {}", layout.name()),
    };
    let text_result = match text {
        Some(text) => runtime.block_on(
            connection
                .as_ref()
                .expect("connection was created")
                .send_text(&text),
        )?,
        None => "Connected".to_owned(),
    };

    let result = match request {
        WorkerRequest::SendKey(name) => runtime.block_on(
            connection
                .as_ref()
                .expect("connection was created")
                .send_key(&name),
        )?,
        WorkerRequest::SendCombo(modifiers, key) => {
            let modifier_refs: Vec<&str> = modifiers.iter().map(String::as_str).collect();
            runtime.block_on(
                connection
                    .as_ref()
                    .expect("connection was created")
                    .send_combo(&modifier_refs, &key),
            )?
        }
        _ => text_result,
    };

    Ok(format!("{layout_result}; {result}"))
}

impl eframe::App for BthidApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        while let Ok(response) = self.response_rx.try_recv() {
            match response {
                WorkerResponse::Status(message) => {
                    self.status = message;
                    self.busy = false;
                }
            }
        }

        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("bthid");

            ui.horizontal(|ui| {
                ui.label("Target layout:");
                ui.radio_value(&mut self.layout, TargetLayout::Us, "US");
                ui.radio_value(&mut self.layout, TargetLayout::De, "DE");
            });

            ui.text_edit_multiline(&mut self.text);

            ui.label("Special keys:");
            ui.horizontal_wrapped(|ui| {
                for key in [
                    "ENTER",
                    "TAB",
                    "ESC",
                    "BACKSPACE",
                    "DELETE",
                    "HOME",
                    "END",
                    "UP",
                    "DOWN",
                    "LEFT",
                    "RIGHT",
                ] {
                    if ui.button(key).clicked() {
                        self.busy = true;
                        self.status = format!("Sending {key}...");
                        self.send_request(WorkerRequest::SendKey(key.to_owned()));
                    }
                }
            });

            ui.horizontal_wrapped(|ui| {
                for number in 1..=12 {
                    let key = format!("F{number}");
                    if ui.button(&key).clicked() {
                        self.busy = true;
                        self.status = format!("Sending {key}...");
                        self.send_request(WorkerRequest::SendKey(key));
                    }
                }
            });

            ui.label("Common combinations:");
            ui.horizontal_wrapped(|ui| {
                let combinations = [
                    ("Ctrl+Alt+Del", vec!["CTRL", "ALT", "DELETE"]),
                    ("Alt+Tab", vec!["ALT", "TAB"]),
                    ("Alt+F4", vec!["ALT", "F4"]),
                    ("Win+R", vec!["WIN", "R"]),
                ];
                for (label, parts) in combinations {
                    if ui.button(label).clicked() {
                        self.busy = true;
                        self.status = format!("Sending {label}...");
                        let key = parts.last().expect("combo has a key").to_string();
                        let modifiers = parts[..parts.len() - 1]
                            .iter()
                            .map(|value| value.to_string())
                            .collect();
                        self.send_request(WorkerRequest::SendCombo(modifiers, key));
                    }
                }
            });

            ui.horizontal(|ui| {
                let connect = ui.button("Connect");
                let send = ui.add_enabled(
                    !self.busy && !self.text.is_empty(),
                    egui::Button::new("Send text"),
                );
                let clipboard = ui.add_enabled(!self.busy, egui::Button::new("Send clipboard"));

                if connect.clicked() {
                    self.busy = true;
                    self.status = "Connecting...".to_owned();
                    self.send_request(WorkerRequest::Connect(self.layout));
                }
                if send.clicked() {
                    self.busy = true;
                    self.status = "Sending text...".to_owned();
                    self.send_request(WorkerRequest::SendText(self.layout, self.text.clone()));
                }
                if clipboard.clicked() {
                    self.busy = true;
                    self.status = "Reading clipboard...".to_owned();
                    self.send_request(WorkerRequest::SendClipboard(self.layout));
                }
            });

            ui.separator();
            ui.label(format!("Status: {}", self.status));
        });
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions::default();
    eframe::run_native(
        "bthid",
        options,
        Box::new(|cc| Ok(Box::new(BthidApp::new(cc)))),
    )
}
