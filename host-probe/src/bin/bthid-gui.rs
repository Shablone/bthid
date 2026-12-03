use arboard::Clipboard;
use eframe::egui;
use std::collections::VecDeque;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use bthid_host_probe::{BthidConnection, DEFAULT_DEVICE_NAME, MouseAction, TargetLayout};

enum WorkerRequest {
    Connect(TargetLayout),
    SendText(TargetLayout, String),
    SendClipboard(TargetLayout),
    SendKey(TargetLayout, String),
    SendCombo(TargetLayout, Vec<String>, String),
    Mouse(MouseAction),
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
    status: String,
    busy: bool,
    connected: bool,
    mouse_enabled: bool,
    mouse_queue: MouseQueue,
    mouse_pos: Option<egui::Pos2>,
    mouse_remainder: egui::Vec2,
    wheel_remainder: f32,
    mouse_left_pressed: bool,
    mouse_right_pressed: bool,
    request_tx: mpsc::Sender<WorkerRequest>,
    response_rx: mpsc::Receiver<WorkerResponse>,
}

impl BthidApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let (request_tx, request_rx) = mpsc::channel();
        let (response_tx, response_rx) = mpsc::channel();
        let egui_ctx = cc.egui_ctx.clone();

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
                let result = run_request(&runtime, &mut connection, &mut active_layout, request);
                let ok = result.is_ok();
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
            status: "Disconnected".to_owned(),
            busy: false,
            connected: false,
            mouse_enabled: false,
            mouse_queue: MouseQueue::default(),
            mouse_pos: None,
            mouse_remainder: egui::Vec2::ZERO,
            wheel_remainder: 0.0,
            mouse_left_pressed: false,
            mouse_right_pressed: false,
            request_tx,
            response_rx,
        }
    }

    fn send_request(&mut self, request: WorkerRequest) {
        if self.request_tx.send(request).is_err() {
            self.busy = false;
            self.connected = false;
            self.mouse_enabled = false;
            self.mouse_queue.0.clear();
            self.status = "Error: worker stopped".to_owned();
        }
    }

    fn stop_mouse(&mut self) {
        self.mouse_enabled = false;
        self.mouse_queue.0.clear();
        self.mouse_pos = None;
        self.mouse_remainder = egui::Vec2::ZERO;
        self.wheel_remainder = 0.0;
        self.mouse_left_pressed = false;
        self.mouse_right_pressed = false;
    }

    fn queue_mouse(&mut self, result: Result<(), &'static str>) {
        if let Err(error) = result {
            self.stop_mouse();
            self.status = format!("Error: {error}; mouse control stopped");
        }
    }
}

fn run_request(
    runtime: &tokio::runtime::Runtime,
    connection: &mut Option<BthidConnection>,
    active_layout: &mut Option<TargetLayout>,
    request: WorkerRequest,
) -> Result<String, Box<dyn std::error::Error>> {
    if let WorkerRequest::Mouse(action) = request {
        return runtime.block_on(
            connection
                .as_ref()
                .ok_or("Mouse control requires a connection")?
                .send_mouse(action),
        );
    }
    let (layout, text) = match &request {
        WorkerRequest::Connect(layout) => (*layout, None),
        WorkerRequest::SendText(layout, text) => (*layout, Some(text.clone())),
        WorkerRequest::SendClipboard(layout) => {
            let mut clipboard = Clipboard::new()?;
            (*layout, Some(clipboard.get_text()?))
        }
        WorkerRequest::SendKey(layout, _) => (*layout, None),
        WorkerRequest::SendCombo(layout, _, _) => (*layout, None),
        WorkerRequest::Mouse(_) => unreachable!(),
    };

    if connection.is_none() {
        *connection = Some(runtime.block_on(BthidConnection::connect(
            DEFAULT_DEVICE_NAME,
            Duration::from_secs(4),
        ))?);
    }

    let layout_result = if *active_layout == Some(layout) {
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
        WorkerRequest::SendKey(_, name) => runtime.block_on(
            connection
                .as_ref()
                .expect("connection was created")
                .send_key(&name),
        )?,
        WorkerRequest::SendCombo(_, modifiers, key) => {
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

        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("bthid");

            ui.horizontal(|ui| {
                ui.label("Target layout:");
                ui.radio_value(&mut self.layout, TargetLayout::Us, "US");
                ui.radio_value(&mut self.layout, TargetLayout::De, "DE");
            });

            ui.text_edit_multiline(&mut self.text);
            ui.label("Line breaks send Enter, including a trailing line break.");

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
            ui.label("Mouse:");
            ui.label("Use a separate target PC to avoid mouse feedback.");
            let enabled = ui.add_enabled(
                self.connected,
                egui::Checkbox::new(&mut self.mouse_enabled, "Enable mouse control"),
            );
            if enabled.changed() && !self.mouse_enabled {
                self.stop_mouse();
            }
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
                                    self.mouse_remainder += pos - previous;
                                    let x = self.mouse_remainder.x.trunc() as i32;
                                    let y = self.mouse_remainder.y.trunc() as i32;
                                    self.mouse_remainder -= egui::vec2(x as f32, y as f32);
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
                        } => {
                            let (held, action) = match button {
                                egui::PointerButton::Primary => {
                                    (&mut self.mouse_left_pressed, MouseAction::LeftClick)
                                }
                                egui::PointerButton::Secondary => {
                                    (&mut self.mouse_right_pressed, MouseAction::RightClick)
                                }
                                _ => continue,
                            };
                            let clicked = !pressed && *held && rect.contains(pos);
                            *held = pressed && rect.contains(pos);
                            if clicked {
                                let result = self.mouse_queue.push(PendingMouse::Click(action));
                                self.queue_mouse(result);
                            }
                        }
                        egui::Event::MouseWheel { unit, delta, .. } if self.mouse_pos.is_some() => {
                            let scale = match unit {
                                egui::MouseWheelUnit::Point => 40.0,
                                egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => 1.0,
                            };
                            self.wheel_remainder += delta.y / scale;
                            let wheel = self.wheel_remainder.trunc() as i32;
                            self.wheel_remainder -= wheel as f32;
                            let result = self.mouse_queue.push_move(0, 0, wheel);
                            self.queue_mouse(result);
                        }
                        _ => {}
                    }
                    if !self.mouse_enabled {
                        break;
                    }
                }
            }
            if self.mouse_enabled
                && !self.busy
                && let Some(action) = self.mouse_queue.pop()
            {
                self.busy = true;
                self.send_request(WorkerRequest::Mouse(action));
            }

            ui.separator();
            ui.label(format!("Status: {}", self.status));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

fn main() -> eframe::Result {
    let options = eframe::NativeOptions::default();
    eframe::run_native(
        "bthid",
        options,
        Box::new(|cc| Ok(Box::new(BthidApp::new(cc)))),
    )
}
