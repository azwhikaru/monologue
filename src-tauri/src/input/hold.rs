//! Cross-platform button hold/repeat state machine supporting:
//! - Immediate execution (`LongPressBehavior::None`)
//! - Auto-repeat while held (`LongPressBehavior::Repeat`)
//! - Separate short-press vs. long-press action (`LongPressBehavior::Action`)

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::config::{ButtonMapping, LongPressBehavior, MappingAction};
use crate::input::actions::{is_cursor_move, set_cursor_direction, stop_cursor_movement};
use crate::remote::buttons::RemoteButton;

const MAX_REPEAT_DURATION: Duration = Duration::from_secs(30);

struct HoldState {
    cancelled: bool,
    fired_long: bool,
    active_long_action: Option<MappingAction>,
}

type HoldSignal = Arc<(Mutex<HoldState>, Condvar)>;

pub struct HoldManager {
    active: Mutex<HashMap<RemoteButton, HoldSignal>>,
}

impl Default for HoldManager {
    fn default() -> Self {
        Self::new()
    }
}

impl HoldManager {
    pub fn new() -> Self {
        Self {
            active: Mutex::new(HashMap::new()),
        }
    }

    pub fn cancel_all(&self) {
        let entries: Vec<HoldSignal> = {
            let mut guard = self.active.lock().unwrap();
            guard.drain().map(|(_, sig)| sig).collect()
        };
        for sig in entries {
            let (lock, cvar) = &*sig;
            let mut st = lock.lock().unwrap();
            st.cancelled = true;
            cvar.notify_all();
        }
        stop_cursor_movement();
    }

    pub fn handle_edge<FExec, FVoice, FLong>(
        &self,
        btn: RemoteButton,
        pressed: bool,
        mapping: &ButtonMapping,
        on_exec: FExec,
        on_voice: FVoice,
        on_long_trigger: FLong,
    ) where
        FExec: Fn(MappingAction, bool) + Send + Sync + 'static,
        FVoice: Fn(bool) + Send + Sync + 'static,
        FLong: Fn(RemoteButton) + Send + Sync + 'static,
    {
        // Primary VoiceTrigger and cursor-move actions manage continuous hold directly
        match &mapping.action {
            MappingAction::VoiceTrigger { .. } => {
                on_voice(pressed);
                return;
            }
            MappingAction::Mouse { kind } if is_cursor_move(*kind) => {
                set_cursor_direction(*kind, pressed);
                return;
            }
            _ => {}
        }

        if pressed {
            // Cancel any stale hold for this button first
            if let Some(prev) = self.active.lock().unwrap().remove(&btn) {
                let (lock, cvar) = &*prev;
                lock.lock().unwrap().cancelled = true;
                cvar.notify_all();
            }

            match &mapping.long_press {
                LongPressBehavior::None => {
                    if !matches!(mapping.action, MappingAction::Passthrough) {
                        on_exec(mapping.action.clone(), false);
                    }
                }
                LongPressBehavior::Repeat {
                    delay_ms,
                    interval_ms,
                } => {
                    if matches!(mapping.action, MappingAction::Passthrough) {
                        return;
                    }
                    let primary = mapping.action.clone();
                    on_exec(primary.clone(), false);

                    let sig: HoldSignal = Arc::new((
                        Mutex::new(HoldState {
                            cancelled: false,
                            fired_long: false,
                            active_long_action: None,
                        }),
                        Condvar::new(),
                    ));
                    self.active.lock().unwrap().insert(btn, Arc::clone(&sig));

                    let delay = Duration::from_millis((*delay_ms).clamp(100, 2000));
                    let interval = Duration::from_millis((*interval_ms).clamp(30, 2000));

                    std::thread::spawn(move || {
                        let started = Instant::now();
                        let (lock, cvar) = &*sig;
                        let mut st = lock.lock().unwrap();
                        let (guard, _) = cvar
                            .wait_timeout_while(st, delay, |s| !s.cancelled)
                            .unwrap();
                        st = guard;
                        while !st.cancelled && started.elapsed() < MAX_REPEAT_DURATION {
                            drop(st);
                            on_exec(primary.clone(), false);
                            st = lock.lock().unwrap();
                            if st.cancelled {
                                break;
                            }
                            let (guard, _) = cvar
                                .wait_timeout_while(st, interval, |s| !s.cancelled)
                                .unwrap();
                            st = guard;
                        }
                    });
                }
                LongPressBehavior::Action {
                    threshold_ms,
                    action: long_action,
                } => {
                    let long_act = long_action.clone();
                    let sig: HoldSignal = Arc::new((
                        Mutex::new(HoldState {
                            cancelled: false,
                            fired_long: false,
                            active_long_action: None,
                        }),
                        Condvar::new(),
                    ));
                    self.active.lock().unwrap().insert(btn, Arc::clone(&sig));

                    let threshold = Duration::from_millis((*threshold_ms).clamp(150, 3000));
                    std::thread::spawn(move || {
                        let (lock, cvar) = &*sig;
                        let mut st = lock.lock().unwrap();
                        let (guard, _) = cvar
                            .wait_timeout_while(st, threshold, |s| !s.cancelled)
                            .unwrap();
                        st = guard;
                        if st.cancelled {
                            return;
                        }
                        st.fired_long = true;
                        st.active_long_action = Some(long_act.clone());
                        drop(st);

                        match &long_act {
                            MappingAction::VoiceTrigger { .. } => {
                                on_voice(true);
                                on_long_trigger(btn);
                            }
                            MappingAction::Mouse { kind } if is_cursor_move(*kind) => {
                                set_cursor_direction(*kind, true);
                                on_long_trigger(btn);
                            }
                            MappingAction::Passthrough => {}
                            other => {
                                on_exec(other.clone(), true);
                                on_long_trigger(btn);
                            }
                        }
                    });
                }
            }
            return;
        }

        // Release edge
        let removed = self.active.lock().unwrap().remove(&btn);
        let Some(sig) = removed else {
            return;
        };

        let (fired_long, active_long) = {
            let (lock, cvar) = &*sig;
            let mut st = lock.lock().unwrap();
            st.cancelled = true;
            let res = (st.fired_long, st.active_long_action.take());
            cvar.notify_all();
            res
        };

        if matches!(mapping.long_press, LongPressBehavior::Action { .. }) {
            if !fired_long {
                if !matches!(mapping.action, MappingAction::Passthrough) {
                    on_exec(mapping.action.clone(), false);
                }
            } else if let Some(long_act) = active_long {
                match long_act {
                    MappingAction::VoiceTrigger { .. } => on_voice(false),
                    MappingAction::Mouse { kind } if is_cursor_move(kind) => {
                        set_cursor_direction(kind, false);
                    }
                    _ => {}
                }
            }
        }
    }
}

static GLOBAL_HOLD: OnceLock<HoldManager> = OnceLock::new();

fn global_hold() -> &'static HoldManager {
    GLOBAL_HOLD.get_or_init(HoldManager::new)
}

pub fn handle_button_edge<FExec, FVoice, FLong>(
    btn: RemoteButton,
    pressed: bool,
    mapping: &ButtonMapping,
    on_exec: FExec,
    on_voice: FVoice,
    on_long_trigger: FLong,
) where
    FExec: Fn(MappingAction, bool) + Send + Sync + 'static,
    FVoice: Fn(bool) + Send + Sync + 'static,
    FLong: Fn(RemoteButton) + Send + Sync + 'static,
{
    global_hold().handle_edge(btn, pressed, mapping, on_exec, on_voice, on_long_trigger);
}

pub fn cancel_all() {
    global_hold().cancel_all();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::MediaAction;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn make_mapping(action: MappingAction, long_press: LongPressBehavior) -> ButtonMapping {
        ButtonMapping {
            intercept: true,
            action,
            custom_hid_usage: None,
            long_press,
        }
    }

    #[test]
    fn short_press_fires_primary_when_released_before_threshold() {
        let mgr = HoldManager::new();
        let events = Arc::new(Mutex::new(Vec::<(String, bool)>::new()));
        let long_hits = Arc::new(AtomicUsize::new(0));
        let mapping = make_mapping(
            MappingAction::Media {
                kind: MediaAction::PlayPause,
            },
            LongPressBehavior::Action {
                threshold_ms: 200,
                action: MappingAction::Media {
                    kind: MediaAction::NextTrack,
                },
            },
        );

        let e1 = Arc::clone(&events);
        let l1 = Arc::clone(&long_hits);
        mgr.handle_edge(
            RemoteButton::YouTube,
            true,
            &mapping,
            move |a, is_long| e1.lock().unwrap().push((format!("{a:?}"), is_long)),
            |_| {},
            move |_| {
                l1.fetch_add(1, Ordering::Relaxed);
            },
        );
        std::thread::sleep(Duration::from_millis(30));

        let e2 = Arc::clone(&events);
        mgr.handle_edge(
            RemoteButton::YouTube,
            false,
            &mapping,
            move |a, is_long| e2.lock().unwrap().push((format!("{a:?}"), is_long)),
            |_| {},
            |_| {},
        );
        std::thread::sleep(Duration::from_millis(240));

        let recorded = events.lock().unwrap();
        assert_eq!(recorded.len(), 1);
        assert!(!recorded[0].1);
        assert!(recorded[0].0.contains("PlayPause"));
        assert_eq!(long_hits.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn long_press_fires_secondary_and_suppresses_short_press_on_release() {
        let mgr = HoldManager::new();
        let events = Arc::new(Mutex::new(Vec::<(String, bool)>::new()));
        let long_hits = Arc::new(AtomicUsize::new(0));
        let mapping = make_mapping(
            MappingAction::Media {
                kind: MediaAction::PlayPause,
            },
            LongPressBehavior::Action {
                threshold_ms: 150,
                action: MappingAction::Media {
                    kind: MediaAction::NextTrack,
                },
            },
        );

        let e1 = Arc::clone(&events);
        let l1 = Arc::clone(&long_hits);
        mgr.handle_edge(
            RemoteButton::YouTube,
            true,
            &mapping,
            move |a, is_long| e1.lock().unwrap().push((format!("{a:?}"), is_long)),
            |_| {},
            move |_| {
                l1.fetch_add(1, Ordering::Relaxed);
            },
        );
        std::thread::sleep(Duration::from_millis(220));

        let e2 = Arc::clone(&events);
        mgr.handle_edge(
            RemoteButton::YouTube,
            false,
            &mapping,
            move |a, is_long| e2.lock().unwrap().push((format!("{a:?}"), is_long)),
            |_| {},
            |_| {},
        );

        let recorded = events.lock().unwrap();
        assert_eq!(recorded.len(), 1);
        assert!(recorded[0].1);
        assert!(recorded[0].0.contains("NextTrack"));
        assert_eq!(long_hits.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn repeat_mode_fires_immediately_then_repeats_until_release() {
        let mgr = HoldManager::new();
        let count = Arc::new(AtomicUsize::new(0));
        let mapping = make_mapping(
            MappingAction::KeyCombo {
                keys: vec!["ArrowUp".into()],
            },
            LongPressBehavior::Repeat {
                delay_ms: 100,
                interval_ms: 40,
            },
        );

        let c1 = Arc::clone(&count);
        mgr.handle_edge(
            RemoteButton::Up,
            true,
            &mapping,
            move |_, _| {
                c1.fetch_add(1, Ordering::Relaxed);
            },
            |_| {},
            |_| {},
        );
        assert_eq!(count.load(Ordering::Relaxed), 1);

        std::thread::sleep(Duration::from_millis(230));
        mgr.handle_edge(RemoteButton::Up, false, &mapping, |_, _| {}, |_| {}, |_| {});
        let at_release = count.load(Ordering::Relaxed);
        assert!(at_release >= 3, "expected >=3 repeats, got {at_release}");

        std::thread::sleep(Duration::from_millis(120));
        assert_eq!(count.load(Ordering::Relaxed), at_release);
    }

    #[test]
    fn cancel_all_stops_pending_long_press() {
        let mgr = HoldManager::new();
        let fired = Arc::new(AtomicUsize::new(0));
        let mapping = make_mapping(
            MappingAction::Media {
                kind: MediaAction::PlayPause,
            },
            LongPressBehavior::Action {
                threshold_ms: 150,
                action: MappingAction::Media {
                    kind: MediaAction::Stop,
                },
            },
        );

        let f1 = Arc::clone(&fired);
        mgr.handle_edge(
            RemoteButton::Netflix,
            true,
            &mapping,
            move |_, _| {
                f1.fetch_add(1, Ordering::Relaxed);
            },
            |_| {},
            |_| {},
        );
        std::thread::sleep(Duration::from_millis(30));
        mgr.cancel_all();
        std::thread::sleep(Duration::from_millis(220));
        assert_eq!(fired.load(Ordering::Relaxed), 0);
    }
}
