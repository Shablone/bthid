use super::keys::{hid_usage, is_release_key};
use super::mouse::{MOUSE_MOVE_INTERVAL, MouseQueue, PendingMouse, take_whole};
use super::worker::{self, WorkerRequest, WorkerResponse};
use bthid_host_probe::{MouseAction, TargetLayout};
use eframe::egui;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

pub(crate) struct BthidApp {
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
    pub(crate) fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let move_in_flight = Arc::new(AtomicBool::new(false));
        let (request_tx, response_rx) =
            worker::spawn(cc.egui_ctx.clone(), Arc::clone(&move_in_flight));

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
        self.mouse_queue.clear();
        self.reset_pointer();
        self.wheel_remainder = 0.0;
    }

    fn reset_pointer(&mut self) {
        self.mouse_pos = None;
        self.mouse_remainder = egui::Vec2::ZERO;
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
        match self.mouse_queue.front() {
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
                } if is_release_key(key, physical_key) => {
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
                                self.reset_pointer();
                            }
                        }
                        egui::Event::PointerGone => self.reset_pointer(),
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
