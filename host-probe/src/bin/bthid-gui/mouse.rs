use bthid_host_probe::MouseAction;
use std::collections::VecDeque;
use std::time::Duration;

// Spacing between unacknowledged mouse moves; queued motion is coalesced in between.
pub(crate) const MOUSE_MOVE_INTERVAL: Duration = Duration::from_millis(20);

// Returns the whole units accumulated in `remainder` after adding `delta`.
pub(crate) fn take_whole(remainder: &mut f32, delta: f32) -> i32 {
    *remainder += delta;
    let whole = remainder.trunc();
    *remainder -= whole;
    whole as i32
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PendingMouse {
    Move(i32, i32, i32),
    Click(MouseAction),
}

#[derive(Default)]
pub(crate) struct MouseQueue(VecDeque<PendingMouse>);

impl MouseQueue {
    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    pub(crate) fn front(&self) -> Option<&PendingMouse> {
        self.0.front()
    }

    pub(crate) fn push_move(&mut self, x: i32, y: i32, wheel: i32) -> Result<(), &'static str> {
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

    pub(crate) fn push(&mut self, event: PendingMouse) -> Result<(), &'static str> {
        if self.0.len() >= 32 {
            return Err("Mouse input queue is full");
        }
        self.0.push_back(event);
        Ok(())
    }

    // Takes the next action; a move is split into parts that fit the HID report range.
    pub(crate) fn pop(&mut self) -> Option<MouseAction> {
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
