#![windows_subsystem = "windows"]

use arboard::Clipboard;
use eframe::egui;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

// Spacing between unacknowledged mouse moves; queued motion is coalesced in between.
const MOUSE_MOVE_INTERVAL: Duration = Duration::from_millis(20);

use bthid_host_probe::{BthidConnection, DEFAULT_DEVICE_NAME, MouseAction, TargetLayout};

// Returns the whole units accumulated in `remainder` after adding `delta`.
fn take_whole(remainder: &mut f32, delta: f32) -> i32 {
    *remainder += delta;
    let whole = remainder.trunc();
    *remainder -= whole;
    whole as i32
}

enum WorkerRequest {
    Connect(TargetLayout),
    SendText(TargetLayout, String),
    SendClipboard(TargetLayout),
    SendKey(TargetLayout, String),
    SendCombo(TargetLayout, Vec<String>, String),
    Mouse(MouseAction),
    Key { down: bool, usage: u8 },
    ReleaseKeys,
}

enum WorkerResponse {
    Status {
        message: String,
        ok: bool,
        mouse: bool,
    },
}

#[derive(Debug, PartialEq, Eq)]
enum PendingMouse {
    Move(i32, i32, i32),
    Click(MouseAction),
}

#[derive(Default)]
struct MouseQueue(VecDeque<PendingMouse>);

impl MouseQueue {
    fn push_move(&mut self, x: i32, y: i32, wheel: i32) -> Result<(), &'static str> {
        if x == 0 && y == 0 && wheel == 0 {
            return Ok(());
        }
        if [x, y, wheel]
            .iter()
            .any(|value| value.unsigned_abs() > 4096)
        {
            return Err("Mouse input is arriving faster than it can be sent");
        }
        if let Some(PendingMouse::Move(px, py, pw)) = self.0.back_mut() {
            let next = (*px + x, *py + y, *pw + wheel);
            if next.0.abs() > 4096 || next.1.abs() > 4096 || next.2.abs() > 4096 {
                return Err("Mouse input is arriving faster than it can be sent");
            }
            (*px, *py, *pw) = next;
            return Ok(());
        }
        self.push(PendingMouse::Move(x, y, wheel))
    }

    fn push(&mut self, event: PendingMouse) -> Result<(), &'static str> {
        if self.0.len() >= 32 {
            return Err("Mouse input queue is full");
        }
        self.0.push_back(event);
        Ok(())
    }

    fn pop(&mut self) -> Option<MouseAction> {
        match self.0.front_mut()? {
            PendingMouse::Click(action) => {
                let action = *action;
                self.0.pop_front();
                Some(action)
            }
            PendingMouse::Move(x, y, wheel) => {
                let take = |value: &mut i32| {
                    let part = (*value).clamp(-127, 127);
                    *value -= part;
                    part as i8
                };
                let action = MouseAction::Move {
                    x: take(x),
                    y: take(y),
                    wheel: take(wheel),
                };
                if *x == 0 && *y == 0 && *wheel == 0 {
                    self.0.pop_front();
                }
                Some(action)
            }
        }
    }
}

struct BthidApp {
    layout: TargetLayout,
    text: String,
    send_on_enter: bool,
    status: String,
    busy: bool,
    connected: bool,
    mouse_enabled: bool,
    capturing: bool,
    grab_applied: bool,
    mouse_sensitivity: f32,
    mouse_queue: MouseQueue,
    mouse_pos: Option<egui::Pos2>,
    mouse_remainder: egui::Vec2,
    wheel_remainder: f32,
    last_move_sent: std::time::Instant,
    move_in_flight: Arc<AtomicBool>,
    mouse_left_pressed: bool,
    mouse_right_pressed: bool,
    release_keys_pending: bool,
    request_tx: mpsc::Sender<WorkerRequest>,
    response_rx: mpsc::Receiver<WorkerResponse>,
}

impl BthidApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let (request_tx, request_rx) = mpsc::channel();
        let (response_tx, response_rx) = mpsc::channel();
        let egui_ctx = cc.egui_ctx.clone();

        let move_in_flight = Arc::new(AtomicBool::new(false));
        let worker_move_in_flight = Arc::clone(&move_in_flight);
        thread::spawn(move || {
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
                let move_request =
                    matches!(request, WorkerRequest::Mouse(MouseAction::Move { .. }));
                let unacked = move_request || matches!(request, WorkerRequest::Key { .. });
                let result = run_request(&runtime, &mut connection, &mut active_layout, request);
                let ok = result.is_ok();
                if move_request {
                    worker_move_in_flight.store(false, Ordering::Release);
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
                            && let Err(disconnect_error) =
                                runtime.block_on(old_connection.disconnect())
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
        });

        Self {
            layout: TargetLayout::De,
            text: String::new(),
            send_on_enter: false,
            status: "Disconnected".to_owned(),
            busy: false,
            connected: false,
            mouse_enabled: false,
            capturing: false,
            grab_applied: false,
            mouse_sensitivity: 1.0,
            mouse_queue: MouseQueue::default(),
            mouse_pos: None,
            mouse_remainder: egui::Vec2::ZERO,
            wheel_remainder: 0.0,
            last_move_sent: std::time::Instant::now(),
            move_in_flight,
            mouse_left_pressed: false,
            mouse_right_pressed: false,
            release_keys_pending: false,
            request_tx,
            response_rx,
        }
    }

    fn send_request(&mut self, request: WorkerRequest) {
        if self.request_tx.send(request).is_err() {
            self.busy = false;
            self.connected = false;
            self.stop_mouse();
            self.status = "Error: worker stopped".to_owned();
        }
    }

    fn start_send_text(&mut self) {
        self.busy = true;
        self.status = "Sending text...".to_owned();
        self.send_request(WorkerRequest::SendText(self.layout, self.text.clone()));
    }

    fn stop_mouse(&mut self) {
        self.mouse_enabled = false;
        self.release_capture();
    }

    // Clears all local input state; the cursor grab itself is undone in `sync_capture`.
    // Keys the target still holds are released by `ui`, since this runs without a worker call.
    fn release_capture(&mut self) {
        if self.capturing {
            self.release_keys_pending = true;
        }
        self.capturing = false;
        self.mouse_queue.0.clear();
        self.mouse_pos = None;
        self.mouse_remainder = egui::Vec2::ZERO;
        self.wheel_remainder = 0.0;
        self.mouse_left_pressed = false;
        self.mouse_right_pressed = false;
    }

    fn start_capture(&mut self) {
        self.release_capture();
        self.capturing = true;
    }

    fn sync_capture(&mut self, ctx: &egui::Context) {
        if self.capturing == self.grab_applied {
            return;
        }
        let (grab, visible) = if self.capturing {
            (egui::viewport::CursorGrab::Confined, false)
        } else {
            (egui::viewport::CursorGrab::None, true)
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::CursorGrab(grab));
        ctx.send_viewport_cmd(egui::ViewportCommand::CursorVisible(visible));
        self.grab_applied = self.capturing;
    }

    // Registers a click on release, but only if the press also happened where it counts.
    fn mouse_button(&mut self, button: egui::PointerButton, pressed: bool, inside: bool) {
        let (held, action) = match button {
            egui::PointerButton::Primary => (&mut self.mouse_left_pressed, MouseAction::LeftClick),
            egui::PointerButton::Secondary => {
                (&mut self.mouse_right_pressed, MouseAction::RightClick)
            }
            _ => return,
        };
        let clicked = !pressed && *held && inside;
        *held = pressed && inside;
        if clicked {
            let result = self.mouse_queue.push(PendingMouse::Click(action));
            self.queue_mouse(result);
        }
    }

    fn mouse_wheel(&mut self, unit: egui::MouseWheelUnit, delta_y: f32) {
        let scale = match unit {
            egui::MouseWheelUnit::Point => 40.0,
            egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => 1.0,
        };
        let wheel = take_whole(&mut self.wheel_remainder, delta_y / scale);
        let result = self.mouse_queue.push_move(0, 0, wheel);
        self.queue_mouse(result);
    }

    // Sends at most one queued move per interval without waiting for an ACK, so motion
    // stays smooth; clicks wait for their ACK and keep their order relative to moves.
    fn pump_mouse(&mut self, ctx: &egui::Context) {
        if !(self.mouse_enabled || self.capturing) {
            return;
        }
        match self.mouse_queue.0.front() {
            None => {}
            Some(PendingMouse::Move(..)) => {
                // The worker wakes the UI when the previous move is written, so
                // motion keeps accumulating here instead of piling up in the channel.
                if self.move_in_flight.load(Ordering::Acquire) {
                    return;
                }
                let elapsed = self.last_move_sent.elapsed();
                if elapsed < MOUSE_MOVE_INTERVAL {
                    ctx.request_repaint_after(MOUSE_MOVE_INTERVAL - elapsed);
                    return;
                }
                if let Some(action) = self.mouse_queue.pop() {
                    self.last_move_sent = std::time::Instant::now();
                    self.move_in_flight.store(true, Ordering::Release);
                    self.send_request(WorkerRequest::Mouse(action));
                }
            }
            Some(PendingMouse::Click(_)) => {
                if self.busy {
                    return;
                }
                if let Some(action) = self.mouse_queue.pop() {
                    self.busy = true;
                    self.send_request(WorkerRequest::Mouse(action));
                }
            }
        }
    }

    fn handle_capture_input(&mut self, ui: &egui::Ui) {
        let (events, focused) = ui.input(|input| (input.events.clone(), input.focused));
        if !focused {
            self.release_capture();
            return;
        }
        for event in events {
            match event {
                egui::Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    ..
                } if key == egui::Key::AltRight || physical_key == Some(egui::Key::AltRight) => {
                    self.release_capture();
                    return;
                }
                egui::Event::MouseMoved(delta) => {
                    let x = take_whole(
                        &mut self.mouse_remainder.x,
                        delta.x * self.mouse_sensitivity,
                    );
                    let y = take_whole(
                        &mut self.mouse_remainder.y,
                        delta.y * self.mouse_sensitivity,
                    );
                    let result = self.mouse_queue.push_move(x, y, 0);
                    self.queue_mouse(result);
                }
                egui::Event::PointerButton {
                    button, pressed, ..
                } => self.mouse_button(button, pressed, true),
                egui::Event::MouseWheel { unit, delta, .. } => self.mouse_wheel(unit, delta.y),
                egui::Event::Key {
                    physical_key: Some(physical_key),
                    pressed,
                    repeat: false,
                    ..
                } => {
                    if let Some(usage) = hid_usage(physical_key) {
                        self.send_request(WorkerRequest::Key {
                            down: pressed,
                            usage,
                        });
                    }
                }
                _ => {}
            }
            if !self.capturing {
                return;
            }
        }
    }

    fn queue_mouse(&mut self, result: Result<(), &'static str>) {
        if let Err(error) = result {
            self.stop_mouse();
            self.status = format!("Error: {error}; mouse control stopped");
        }
    }
}

// Maps a physical key to its USB HID keyboard usage (page 0x07). Physical keys keep the
// target's own layout in charge, which is what a passthrough needs.
fn hid_usage(key: egui::Key) -> Option<u8> {
    use egui::Key::*;
    Some(match key {
        A => 0x04,
        B => 0x05,
        C => 0x06,
        D => 0x07,
        E => 0x08,
        F => 0x09,
        G => 0x0A,
        H => 0x0B,
        I => 0x0C,
        J => 0x0D,
        K => 0x0E,
        L => 0x0F,
        M => 0x10,
        N => 0x11,
        O => 0x12,
        P => 0x13,
        Q => 0x14,
        R => 0x15,
        S => 0x16,
        T => 0x17,
        U => 0x18,
        V => 0x19,
        W => 0x1A,
        X => 0x1B,
        Y => 0x1C,
        Z => 0x1D,
        Num1 => 0x1E,
        Num2 => 0x1F,
        Num3 => 0x20,
        Num4 => 0x21,
        Num5 => 0x22,
        Num6 => 0x23,
        Num7 => 0x24,
        Num8 => 0x25,
        Num9 => 0x26,
        Num0 => 0x27,
        Enter => 0x28,
        Escape => 0x29,
        Backspace => 0x2A,
        Tab => 0x2B,
        Space => 0x2C,
        Minus => 0x2D,
        Equals => 0x2E,
        OpenBracket => 0x2F,
        CloseBracket => 0x30,
        Backslash => 0x31,
        Semicolon => 0x33,
        Quote => 0x34,
        Backtick => 0x35,
        Comma => 0x36,
        Period => 0x37,
        Slash => 0x38,
        CapsLock => 0x39,
        F1 => 0x3A,
        F2 => 0x3B,
        F3 => 0x3C,
        F4 => 0x3D,
        F5 => 0x3E,
        F6 => 0x3F,
        F7 => 0x40,
        F8 => 0x41,
        F9 => 0x42,
        F10 => 0x43,
        F11 => 0x44,
        F12 => 0x45,
        PrintScreen => 0x46,
        ScrollLock => 0x47,
        Pause => 0x48,
        Insert => 0x49,
        Home => 0x4A,
        PageUp => 0x4B,
        Delete => 0x4C,
        End => 0x4D,
        PageDown => 0x4E,
        ArrowRight => 0x4F,
        ArrowLeft => 0x50,
        ArrowDown => 0x51,
        ArrowUp => 0x52,
        NumLock => 0x53,
        IntlBackslash => 0x64,
        F13 => 0x68,
        F14 => 0x69,
        F15 => 0x6A,
        F16 => 0x6B,
        F17 => 0x6C,
        F18 => 0x6D,
        F19 => 0x6E,
        F20 => 0x6F,
        F21 => 0x70,
        F22 => 0x71,
        F23 => 0x72,
        F24 => 0x73,
        ControlLeft => 0xE0,
        ShiftLeft => 0xE1,
        AltLeft => 0xE2,
        SuperLeft => 0xE3,
        ControlRight => 0xE4,
        ShiftRight => 0xE5,
        // AltRight is the release key of the capture and is never forwarded.
        SuperRight => 0xE7,
        _ => return None,
    })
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

impl eframe::App for BthidApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        while let Ok(response) = self.response_rx.try_recv() {
            match response {
                WorkerResponse::Status { message, ok, mouse } => {
                    if !mouse || !ok {
                        self.status = message;
                    }
                    self.connected = ok;
                    if !ok {
                        self.stop_mouse();
                    }
                    self.busy = false;
                }
            }
        }

        // Released after capture ends, so keys held on the target do not stay down.
        if self.release_keys_pending && !self.busy {
            self.release_keys_pending = false;
            if self.connected {
                self.busy = true;
                self.status = "Releasing keys...".to_owned();
                self.send_request(WorkerRequest::ReleaseKeys);
            }
        }
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("bthid");

            if self.capturing {
                self.handle_capture_input(ui);
            }
            // While captured, only this view is shown so the hidden pointer cannot
            // trigger any other button.
            if self.capturing {
                ui.label("Mouse captured. Press AltGr or leave the window to release.");
                ui.separator();
                ui.label(format!("Status: {}", self.status));
                self.pump_mouse(ui.ctx());
                return;
            }

            ui.horizontal(|ui| {
                ui.label("Target layout:");
                ui.radio_value(&mut self.layout, TargetLayout::Us, "US");
                ui.radio_value(&mut self.layout, TargetLayout::De, "DE");
            });

            let text_id = egui::Id::unique("text_input");
            let enter_pressed = self.send_on_enter
                && ui.memory(|memory| memory.has_focus(text_id))
                && !ui.input(|input| input.modifiers.shift)
                && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
            ui.add(egui::TextEdit::multiline(&mut self.text).id(text_id));
            if enter_pressed && !self.busy && !self.text.is_empty() {
                self.start_send_text();
                self.text.clear();
            }
            ui.checkbox(&mut self.send_on_enter, "Send on Enter");
            if self.send_on_enter {
                ui.label("Enter sends. Shift+Enter inserts a line break.");
            } else {
                ui.label("Line breaks send Enter, including a trailing line break.");
            }

            ui.label("Special keys:");
            ui.horizontal_wrapped(|ui| {
                for key in [
                    "WIN",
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
                    if ui.add_enabled(!self.busy, egui::Button::new(key)).clicked() {
                        self.busy = true;
                        self.status = format!("Sending {key}...");
                        self.send_request(WorkerRequest::SendKey(self.layout, key.to_owned()));
                    }
                }
            });

            ui.horizontal_wrapped(|ui| {
                for number in 1..=12 {
                    let key = format!("F{number}");
                    if ui
                        .add_enabled(!self.busy, egui::Button::new(&key))
                        .clicked()
                    {
                        self.busy = true;
                        self.status = format!("Sending {key}...");
                        self.send_request(WorkerRequest::SendKey(self.layout, key));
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
                    if ui
                        .add_enabled(!self.busy, egui::Button::new(label))
                        .clicked()
                    {
                        self.busy = true;
                        self.status = format!("Sending {label}...");
                        let key = parts.last().expect("combo has a key").to_string();
                        let modifiers = parts[..parts.len() - 1]
                            .iter()
                            .map(|value| value.to_string())
                            .collect();
                        self.send_request(WorkerRequest::SendCombo(self.layout, modifiers, key));
                    }
                }
            });

            ui.horizontal(|ui| {
                let connect = ui.add_enabled(!self.busy, egui::Button::new("Connect"));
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
                    self.start_send_text();
                }
                if clipboard.clicked() {
                    self.busy = true;
                    self.status = "Reading clipboard...".to_owned();
                    self.send_request(WorkerRequest::SendClipboard(self.layout));
                }
            });

            ui.separator();
            ui.label("Mouse:");
            ui.label("Use a separate target PC to avoid mouse feedback.");
            let enabled = ui.add_enabled(
                self.connected,
                egui::Checkbox::new(&mut self.mouse_enabled, "Enable mouse control"),
            );
            if enabled.changed() && !self.mouse_enabled {
                self.stop_mouse();
            }
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        self.connected && !self.busy,
                        egui::Button::new("Capture mouse (release: AltGr)"),
                    )
                    .clicked()
                {
                    self.mouse_enabled = false;
                    self.start_capture();
                }
                ui.add(
                    egui::Slider::new(&mut self.mouse_sensitivity, 0.25..=4.0)
                        .text("Capture sensitivity"),
                );
            });
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), 160.0),
                egui::Sense::click(),
            );
            ui.painter()
                .rect_filled(rect, 4.0, ui.visuals().widgets.inactive.bg_fill);
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                if self.mouse_enabled {
                    "Move, click or scroll inside this area"
                } else {
                    "Connect and enable mouse control"
                },
                egui::TextStyle::Body.resolve(ui.style()),
                ui.visuals().text_color(),
            );

            if self.mouse_enabled {
                let events = ui.input(|input| input.events.clone());
                for event in events {
                    match event {
                        egui::Event::PointerMoved(pos) => {
                            if rect.contains(pos) {
                                if let Some(previous) = self.mouse_pos {
                                    let delta = pos - previous;
                                    let x = take_whole(&mut self.mouse_remainder.x, delta.x);
                                    let y = take_whole(&mut self.mouse_remainder.y, delta.y);
                                    let result = self.mouse_queue.push_move(x, y, 0);
                                    self.queue_mouse(result);
                                }
                                if self.mouse_enabled {
                                    self.mouse_pos = Some(pos);
                                }
                            } else {
                                self.mouse_pos = None;
                                self.mouse_remainder = egui::Vec2::ZERO;
                                self.mouse_left_pressed = false;
                                self.mouse_right_pressed = false;
                            }
                        }
                        egui::Event::PointerGone => {
                            self.mouse_pos = None;
                            self.mouse_remainder = egui::Vec2::ZERO;
                            self.mouse_left_pressed = false;
                            self.mouse_right_pressed = false;
                        }
                        egui::Event::PointerButton {
                            pos,
                            button,
                            pressed,
                            ..
                        } => self.mouse_button(button, pressed, rect.contains(pos)),
                        egui::Event::MouseWheel { unit, delta, .. } if self.mouse_pos.is_some() => {
                            self.mouse_wheel(unit, delta.y)
                        }
                        _ => {}
                    }
                    if !self.mouse_enabled {
                        break;
                    }
                }
            }
            self.pump_mouse(ui.ctx());

            ui.separator();
            ui.label(format!("Status: {}", self.status));
        });
        self.sync_capture(ui.ctx());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn take_whole_keeps_fraction() {
        let mut rest = 0.0;
        assert_eq!(take_whole(&mut rest, 0.6), 0);
        assert_eq!(take_whole(&mut rest, 0.6), 1);
        assert!((rest - 0.2).abs() < 1e-6);
        assert_eq!(take_whole(&mut rest, -1.7), -1);
    }

    #[test]
    fn queue_coalesces_and_splits_motion_without_reordering_clicks() {
        let mut queue = MouseQueue::default();
        queue.push_move(100, -100, 0).unwrap();
        queue.push_move(100, -50, 1).unwrap();
        queue
            .push(PendingMouse::Click(MouseAction::LeftClick))
            .unwrap();
        queue.push_move(1, 2, 0).unwrap();
        assert_eq!(
            queue.pop(),
            Some(MouseAction::Move {
                x: 127,
                y: -127,
                wheel: 1
            })
        );
        assert_eq!(
            queue.pop(),
            Some(MouseAction::Move {
                x: 73,
                y: -23,
                wheel: 0
            })
        );
        assert_eq!(queue.pop(), Some(MouseAction::LeftClick));
        assert_eq!(
            queue.pop(),
            Some(MouseAction::Move {
                x: 1,
                y: 2,
                wheel: 0
            })
        );
        assert_eq!(queue.pop(), None);
    }

    #[test]
    fn queue_rejects_excessive_backlog() {
        let mut queue = MouseQueue::default();
        assert!(queue.push_move(4097, 0, 0).is_err());
        queue.push_move(4096, 0, 0).unwrap();
        assert!(queue.push_move(1, 0, 0).is_err());
        let mut queue = MouseQueue::default();
        for _ in 0..32 {
            queue
                .push(PendingMouse::Click(MouseAction::RightClick))
                .unwrap();
        }
        assert!(
            queue
                .push(PendingMouse::Click(MouseAction::LeftClick))
                .is_err()
        );
    }
}
