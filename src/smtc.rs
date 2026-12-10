//! Windows' media controls: the media keys of keyboards and headsets, and the
//! little player panel Windows shows with the volume.
use std::sync::mpsc::{channel, Receiver};

use windows::core::HSTRING;
use windows::Foundation::TypedEventHandler;
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls, SystemMediaTransportControlsButton as Button,
    SystemMediaTransportControlsButtonPressedEventArgs as Pressed,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MediaKey {
    Play,
    Pause,
    Stop,
    Next,
    Prev,
}

pub struct Smtc {
    ctl: SystemMediaTransportControls,
    rx: Receiver<MediaKey>,
    /// what Windows was told last: title, artist, state (0 stopped, 1 playing, 2 paused)
    shown: (String, String, u8),
}

impl Smtc {
    /// Registers the player window with Windows.  None on systems without these controls.
    pub fn new(hwnd: isize) -> Option<Smtc> {
        let interop: ISystemMediaTransportControlsInterop =
            windows::core::factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>().ok()?;
        let ctl: SystemMediaTransportControls = unsafe { interop.GetForWindow(HWND(hwnd as *mut _)) }.ok()?;
        ctl.SetIsEnabled(true).ok()?;
        ctl.SetIsPlayEnabled(true).ok()?;
        ctl.SetIsPauseEnabled(true).ok()?;
        ctl.SetIsStopEnabled(true).ok()?;
        ctl.SetIsNextEnabled(true).ok()?;
        ctl.SetIsPreviousEnabled(true).ok()?;
        let (tx, rx) = channel();
        let handler = TypedEventHandler::new(move |_, args: &Option<Pressed>| {
            if let Some(args) = args {
                let key = match args.Button()? {
                    Button::Play => MediaKey::Play,
                    Button::Pause => MediaKey::Pause,
                    Button::Stop => MediaKey::Stop,
                    Button::Next => MediaKey::Next,
                    Button::Previous => MediaKey::Prev,
                    _ => return Ok(()),
                };
                let _ = tx.send(key);
            }
            Ok(())
        });
        ctl.ButtonPressed(&handler).ok()?;
        Some(Smtc {
            ctl,
            rx,
            shown: (String::new(), String::new(), 255),
        })
    }

    /// A media key pressed since the last call.
    pub fn poll(&self) -> Option<MediaKey> {
        self.rx.try_recv().ok()
    }

    /// Tells Windows what plays; does nothing when nothing changed.
    pub fn show(&mut self, title: &str, artist: &str, state: u8) {
        if self.shown.0 == title && self.shown.1 == artist && self.shown.2 == state {
            return;
        }
        self.shown = (title.to_string(), artist.to_string(), state);
        let _ = self.push(title, artist, state);
    }

    fn push(&self, title: &str, artist: &str, state: u8) -> windows::core::Result<()> {
        let updater = self.ctl.DisplayUpdater()?;
        updater.SetType(MediaPlaybackType::Music)?;
        let music = updater.MusicProperties()?;
        music.SetTitle(&HSTRING::from(title))?;
        music.SetArtist(&HSTRING::from(artist))?;
        updater.Update()?;
        self.ctl.SetPlaybackStatus(match state {
            1 => MediaPlaybackStatus::Playing,
            2 => MediaPlaybackStatus::Paused,
            _ => MediaPlaybackStatus::Stopped,
        })
    }
}
