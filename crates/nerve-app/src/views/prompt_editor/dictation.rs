//! Dictation: record, transcribe on the daemon, insert where the inline chip
//! ("Starting", "Listening 0:15", "Transcribing") marks it. One recording app-wide
//! ([`VoiceLock`]); Escape cancels, Alt+V toggles in the focused editor.

use std::time::Duration;

use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, KeyBinding, ParentElement,
    SharedString, Styled, Task, div, prelude::FluentBuilder, px,
};
use nerve_ui::platform::Platform;
use nerve_ui::prelude::*;
use nerve_ui::{Atom, LiveLabel};
use web_time::Instant;

use super::readiness::{MicStart, mic_start, setup_title};
use super::{PromptEditor, PromptEditorEvent, ToggleDictation};
use crate::settings_target::SettingsTarget;
use crate::voice::{VoiceLease, VoiceLock, VoiceRecorder};

/// The chip says "Starting" only when the microphone takes longer than this to
/// open; a shorter wait would just flash it.
const SLOW_START: Duration = Duration::from_millis(400);

pub(super) enum Voice {
    Idle,
    Recording {
        recorder: VoiceRecorder,
        started: Instant,
        /// The chip was put at the caret; before that it is not missed.
        chip_placed: bool,
        /// Re-renders the level meter and the chip's clock.
        _tick: Task<()>,
        /// Submit once the transcript is in.
        send_after: bool,
        lease: VoiceLease,
    },
    Transcribing {
        _task: Task<()>,
        /// The microphone stays taken until the transcript is in.
        lease: VoiceLease,
    },
}

/// The editor's state that its owner's toolbar shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolbarState {
    /// The input level while recording.
    recording: Option<f32>,
    transcribing: bool,
    busy_elsewhere: bool,
    setup: Option<&'static str>,
    uploading: bool,
}

impl ToolbarState {
    /// The input level while recording.
    pub fn level(&self) -> Option<f32> {
        self.recording
    }
}

/// The inline chip. It keeps one width in every state, or the text after it
/// and its icon would move with each change, also with each second.
fn dictation_chip(label: &'static str, time: &str, icon_color: TextColor) -> Atom {
    Atom {
        // The text area places it.
        range: 0..0,
        label: label.into(),
        icon: IconName::Mic,
        icon_color,
        title: None,
        live: Some(LiveLabel {
            detail: time.to_string().into(),
            // Every time up to the 8 minute limit is this long.
            widest: ("Listening".into(), "0:00".into()),
        }),
    }
}

struct KeysBound;

impl gpui::Global for KeysBound {}

/// Binds the dictation key once per app, on first use: Alt+V, and
/// Ctrl+Option+V on macOS, where Option+V types a character.
pub(crate) fn bind_keys(cx: &mut App) {
    if cx.has_global::<KeysBound>() {
        return;
    }
    cx.set_global(KeysBound);
    let keys = if Platform::current().is_mac() {
        "ctrl-alt-v"
    } else {
        "alt-v"
    };
    cx.bind_keys([KeyBinding::new(keys, ToggleDictation, Some("TextArea"))]);
}

impl PromptEditor {
    /// Gives the microphone back when the editor goes away mid-dictation, so
    /// other editors' mic buttons enable again.
    pub(super) fn release_voice_on_drop(cx: &mut Context<Self>) {
        cx.on_release(
            |this, cx| match std::mem::replace(&mut this.voice, Voice::Idle) {
                Voice::Recording {
                    recorder, lease, ..
                } => {
                    recorder.cancel();
                    lease.release(cx);
                }
                Voice::Transcribing { lease, .. } => lease.release(cx),
                Voice::Idle => {}
            },
        )
        .detach();
    }

    pub fn is_recording(&self) -> bool {
        matches!(self.voice, Voice::Recording { .. })
    }

    pub fn is_transcribing(&self) -> bool {
        matches!(self.voice, Voice::Transcribing { .. })
    }

    pub fn toolbar_state(&self, cx: &App) -> ToolbarState {
        ToolbarState {
            recording: match &self.voice {
                Voice::Recording { recorder, .. } => Some(recorder.level()),
                _ => None,
            },
            transcribing: self.is_transcribing(),
            busy_elsewhere: VoiceLock::busy(cx),
            setup: self.setup_title(cx),
            uploading: self.uploading(cx),
        }
    }

    /// Recording or transcribing.
    pub(super) fn dictating(&self) -> bool {
        !matches!(self.voice, Voice::Idle)
    }

    /// While recording, makes the transcript submit once inserted and stops
    /// the recording. `false` (nothing done) when not recording.
    pub(super) fn mark_send_after_transcription(&mut self, cx: &mut Context<Self>) -> bool {
        let Voice::Recording { send_after, .. } = &mut self.voice else {
            return false;
        };
        *send_after = true;
        self.stop_recording(cx);
        true
    }

    pub fn toggle_recording(&mut self, cx: &mut Context<Self>) {
        match self.voice {
            Voice::Idle => self.begin_dictation(cx),
            Voice::Recording { .. } => self.stop_recording(cx),
            Voice::Transcribing { .. } => self.cancel_recording(cx),
        }
        cx.notify();
    }

    /// [`Self::toggle_recording`] that never stops one.
    pub fn start_dictation(&mut self, cx: &mut Context<Self>) {
        if matches!(self.voice, Voice::Idle) {
            self.begin_dictation(cx);
            cx.notify();
        }
    }

    fn setup_title(&self, cx: &App) -> Option<&'static str> {
        self.dictation.read(cx).dictation().and_then(setup_title)
    }

    /// Records, or opens Settings › Dictation when nothing recorded could be
    /// transcribed.
    fn begin_dictation(&mut self, cx: &mut Context<Self>) {
        match mic_start(self.dictation.read(cx).dictation()) {
            #[cfg(target_os = "android")]
            MicStart::Record => self.record_if_allowed(cx),
            #[cfg(not(target_os = "android"))]
            MicStart::Record => self.start_recording(cx),
            MicStart::OpenSettings => self.hub.update(cx, |hub, cx| {
                hub.open_settings(SettingsTarget::page("dictation"), cx)
            }),
            MicStart::Ask => {
                let editor = cx.weak_entity();
                self.dictation.update(cx, |status, cx| {
                    status.refresh(cx, move |result, cx| {
                        let _ = editor.update(cx, |this, cx| match result {
                            Ok(()) if matches!(this.voice, Voice::Idle) => this.begin_dictation(cx),
                            Ok(()) => {}
                            Err(e) => cx.emit(PromptEditorEvent::Error(format!(
                                "Dictation is not available: {e}"
                            ))),
                        });
                    })
                });
            }
        }
    }

    /// Records once the user lets Nerve use the microphone.
    #[cfg(target_os = "android")]
    fn record_if_allowed(&mut self, cx: &mut Context<Self>) {
        let allowed = crate::android::ask_for_microphone(cx);
        cx.spawn(async move |this, cx| {
            // Without an answer, a later tap has asked again.
            let Ok(allowed) = allowed.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if !allowed {
                    cx.emit(PromptEditorEvent::Error(
                        "Allow the microphone for Nerve in Android's settings to dictate.".into(),
                    ));
                } else if matches!(this.voice, Voice::Idle) {
                    this.start_recording(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn start_recording(&mut self, cx: &mut Context<Self>) {
        let Some(lease) = VoiceLock::acquire(cx) else {
            cx.emit(PromptEditorEvent::Error(
                "Voice recording is active elsewhere".into(),
            ));
            return;
        };
        match VoiceRecorder::start() {
            Ok(recorder) => {
                let tick = cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(120))
                            .await;
                        let ended = this
                            .update(cx, |this, cx| {
                                this.sync_dictation_chip(cx);
                                cx.notify();
                                matches!(&this.voice, Voice::Recording { recorder, .. } if recorder.has_ended())
                            })
                            .unwrap_or(true);
                        if ended {
                            let _ = this.update(cx, |this, cx| this.stop_recording(cx));
                            break;
                        }
                    }
                });
                self.voice = Voice::Recording {
                    recorder,
                    started: Instant::now(),
                    chip_placed: false,
                    _tick: tick,
                    send_after: false,
                    lease,
                };
                cx.emit(PromptEditorEvent::Recording);
            }
            Err(e) => {
                lease.release(cx);
                cx.emit(PromptEditorEvent::Error(format!(
                    "Could not start the microphone: {e:#}"
                )));
            }
        }
    }

    /// Discards a recording or a pending transcription.
    pub fn cancel_recording(&mut self, cx: &mut Context<Self>) {
        match std::mem::replace(&mut self.voice, Voice::Idle) {
            Voice::Recording {
                recorder, lease, ..
            } => {
                recorder.cancel();
                lease.release(cx);
            }
            Voice::Transcribing { lease, .. } => lease.release(cx),
            Voice::Idle => {}
        }
        self.sync_dictation_chip(cx);
        cx.notify();
    }

    fn stop_recording(&mut self, cx: &mut Context<Self>) {
        let Voice::Recording {
            recorder,
            send_after,
            lease,
            ..
        } = std::mem::replace(&mut self.voice, Voice::Idle)
        else {
            return;
        };
        let recording = match recorder.stop() {
            Ok(Some(recording)) => recording,
            Ok(None) => {
                lease.release(cx);
                self.show_nothing_heard(cx);
                return;
            }
            Err(e) => {
                lease.release(cx);
                cx.emit(PromptEditorEvent::Error(format!("Recording failed: {e:#}")));
                self.sync_dictation_chip(cx);
                cx.notify();
                return;
            }
        };
        let daemon = self.hub.read(cx).daemon.clone();
        let job = cx.background_executor().spawn(async move {
            nerve_client::transcribe(&daemon, recording.wav, recording.duration).await
        });
        let task = cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                if !matches!(this.voice, Voice::Transcribing { .. }) {
                    return; // cancelled
                }
                if let Voice::Transcribing { lease, .. } =
                    std::mem::replace(&mut this.voice, Voice::Idle)
                {
                    lease.release(cx);
                }
                match result {
                    Ok(text) if !text.trim().is_empty() => {
                        this.insert_transcript(text.trim(), cx);
                        if send_after {
                            cx.emit(PromptEditorEvent::Submit);
                        }
                    }
                    Ok(_) => return this.show_nothing_heard(cx),
                    Err(e) if e.is_empty_transcript() => return this.show_nothing_heard(cx),
                    Err(e) => cx.emit(PromptEditorEvent::Error(format!("Dictation failed: {e}"))),
                }
                this.sync_dictation_chip(cx);
                cx.notify();
            });
        });
        self.voice = Voice::Transcribing { _task: task, lease };
        self.sync_dictation_chip(cx);
        cx.notify();
    }

    /// Says so in the chip for a moment; a recording without words is no
    /// error. It also does not send: the user expects their words in there.
    fn show_nothing_heard(&mut self, cx: &mut Context<Self>) {
        const SHOWN: Duration = Duration::from_millis(2500);
        self.input.update(cx, |input, cx| {
            let at = input
                .inline_chip_offset()
                .unwrap_or_else(|| input.cursor_offset());
            let chip = dictation_chip("Nothing heard", "", TextColor::Muted);
            input.set_inline_chip(at, chip, cx);
        });
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SHOWN).await;
            let _ = this.update(cx, |this, cx| {
                this.sync_dictation_chip(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Inserts a transcript where dictation started (the inline chip), or at
    /// the caret if the chip is gone.
    fn insert_transcript(&mut self, text: &str, cx: &mut Context<Self>) {
        let text = format!("{text} ");
        let replaced = self.input.update(cx, |input, cx| {
            let at = input.inline_chip_offset()?;
            let before = &input.text()[..at];
            let pad = if before.is_empty() || before.ends_with(char::is_whitespace) {
                ""
            } else {
                " "
            };
            input.replace_inline_chip(&format!("{pad}{text}"), cx)
        });
        if replaced.is_none() {
            self.insert_reference(&text, cx);
        }
    }

    /// Mirrors the voice state onto the editor's inline dictation chip
    /// ("Starting", "Listening 0:15", "Transcribing"), anchored
    /// where dictation started.
    fn sync_dictation_chip(&mut self, cx: &mut Context<Self>) {
        let mut place = false;
        let (label, time, color) = match &mut self.voice {
            Voice::Recording {
                recorder,
                started,
                chip_placed,
                ..
            } => {
                let elapsed = recorder.elapsed();
                if elapsed.is_zero() && started.elapsed() < SLOW_START {
                    return;
                }
                place = !std::mem::replace(chip_placed, true);
                if elapsed.is_zero() {
                    // Words said now would be lost.
                    ("Starting", String::new(), TextColor::Muted)
                } else {
                    let secs = elapsed.as_secs();
                    (
                        "Listening",
                        format!("{}:{:02}", secs / 60, secs % 60),
                        TextColor::Status(Tone::Destructive),
                    )
                }
            }
            Voice::Transcribing { .. } => ("Transcribing", String::new(), TextColor::Muted),
            Voice::Idle => {
                self.input.update(cx, |input, cx| {
                    input.remove_inline_chip(cx);
                });
                return;
            }
        };
        self.input.update(cx, |input, cx| {
            // The chip marks where the transcript will go.
            let caret = place.then(|| input.cursor_offset());
            let Some(offset) = caret.or_else(|| input.inline_chip_offset()) else {
                return;
            };
            let chip = dictation_chip(label, &time, color);
            input.set_inline_chip(offset, chip, cx);
        });
    }

    /// The record button: starts, stops (recording) or cancels (transcribing);
    /// right-click cancels. `enabled` is the owner's say; it is also off
    /// while another editor records. Observe the editor to keep it current.
    pub fn render_mic(
        &mut self,
        id: &'static str,
        size: ControlSize,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let elsewhere = matches!(self.voice, Voice::Idle) && VoiceLock::busy(cx);
        let (icon, name, style) = match &self.voice {
            Voice::Idle if elsewhere => (
                IconName::Mic,
                "Voice recording is active elsewhere",
                ButtonStyle::Filled,
            ),
            Voice::Idle => (
                IconName::Mic,
                self.setup_title(cx).unwrap_or("Record voice prompt"),
                ButtonStyle::Filled,
            ),
            Voice::Recording { .. } => (
                IconName::Mic,
                "Stop recording; right-click to cancel",
                ButtonStyle::Tinted(Tone::Destructive),
            ),
            Voice::Transcribing { .. } => (IconName::X, "Cancel transcription", ButtonStyle::Ghost),
        };
        let level = match &self.voice {
            Voice::Recording { recorder, .. } => Some(recorder.level()),
            _ => None,
        };
        let icon_size = if size == ControlSize::Large {
            IconSize::Large
        } else {
            IconSize::Medium
        };
        let c = cx.theme().colors.clone();
        h_flex()
            .id(SharedString::from(format!("{id}-wrap")))
            .relative()
            .on_menu_gesture(cx.listener(|this, _, _, cx| this.cancel_recording(cx)))
            .child(
                IconButton::new(id, icon, name)
                    .tooltip(
                        // The key starts and stops; it does not reach a
                        // transcription.
                        (!matches!(self.voice, Voice::Transcribing { .. }))
                            .then(|| crate::actions::hint(&ToggleDictation, cx))
                            .flatten(),
                    )
                    .style(style)
                    .size(size)
                    .icon_size(icon_size)
                    .disabled(matches!(self.voice, Voice::Idle) && (!enabled || elsewhere))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_recording(cx))),
            )
            .when_some(level, |el, level| {
                // A dot that grows with the input level.
                let size = 4.0 + 6.0 * level.clamp(0.0, 1.0);
                el.child(
                    div()
                        .absolute()
                        .top(px(2.))
                        .right(px(2.))
                        .size(px(size))
                        .rounded_full()
                        .bg(c.destructive.fg),
                )
            })
            .into_any_element()
    }
}
