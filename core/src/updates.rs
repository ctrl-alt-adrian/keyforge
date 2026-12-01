//! Signed application updates, independent of the editor and GUI frameworks.
use self_update::{backends::github, version::bump_is_greater};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, SyncSender},
    thread,
    time::Duration,
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const INSTALL_SUPPORTED: bool = !cfg!(debug_assertions);
pub const CHECK_INTERVAL: Duration = Duration::from_secs(12 * 60 * 60);
const PUBLIC_KEY: [u8; 32] = *include_bytes!("../update-public-key.pub");

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Offer {
    pub version: String,
    pub notes: String,
}

#[derive(Debug, Default)]
pub enum State {
    #[default]
    Idle,
    Checking,
    Current,
    Available(Offer),
    Installing {
        offer: Offer,
        percent: Option<u8>,
    },
    Ready {
        version: String,
        error: Option<String>,
    },
    Failed {
        message: String,
        offer: Option<Offer>,
    },
}

enum Event {
    Checked(Option<Offer>),
    Progress(Option<u8>),
    Installed(String),
    Failed(String, Option<Offer>),
}

#[derive(Default)]
pub struct Updates {
    state: State,
    receiver: Option<Receiver<Event>>,
}

impl Updates {
    pub fn state(&self) -> &State {
        &self.state
    }
    pub fn busy(&self) -> bool {
        self.receiver.is_some()
    }
    pub fn installing(&self) -> bool {
        matches!(self.state, State::Installing { .. })
    }
    pub fn offer(&self) -> Option<&Offer> {
        match &self.state {
            State::Available(offer)
            | State::Failed {
                offer: Some(offer), ..
            } => Some(offer),
            _ => None,
        }
    }
    pub fn check(&mut self, automatic: bool) {
        if self.busy() || matches!(self.state, State::Ready { .. }) {
            return;
        }
        let (sender, receiver) = mpsc::sync_channel(8);
        self.receiver = Some(receiver);
        self.state = State::Checking;
        thread::spawn(move || {
            let result = check(automatic).unwrap_or_else(|error| Event::Failed(error, None));
            let _ = sender.send(result);
        });
    }
    /// The caller must finish the existing save/discard and storage close guard first.
    pub fn install(&mut self) {
        if self.busy() {
            return;
        }
        let Some(offer) = self.offer().cloned() else {
            return;
        };
        if !INSTALL_SUPPORTED {
            self.state = State::Failed {
                message: "Install a packaged release build to enable application updates.".into(),
                offer: Some(offer),
            };
            return;
        }
        let (sender, receiver) = mpsc::sync_channel(8);
        self.receiver = Some(receiver);
        self.state = State::Installing {
            offer: offer.clone(),
            percent: None,
        };
        thread::spawn(move || {
            let result = install(&offer, &sender)
                .map(|()| Event::Installed(offer.version.clone()))
                .unwrap_or_else(|error| Event::Failed(error, Some(offer)));
            let _ = sender.send(result);
        });
    }
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Some(receiver) = &self.receiver {
            let event = match receiver.try_recv() {
                Ok(event) => event,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    let offer = match &self.state {
                        State::Installing { offer, .. } => Some(offer.clone()),
                        _ => None,
                    };
                    self.state = State::Failed {
                        message: "The update worker stopped unexpectedly. Try again.".into(),
                        offer,
                    };
                    self.receiver = None;
                    return true;
                }
            };
            changed = true;
            match event {
                Event::Progress(progress) => {
                    if let State::Installing { percent, .. } = &mut self.state {
                        *percent = progress;
                    }
                    continue;
                }
                Event::Checked(Some(offer)) => self.state = State::Available(offer),
                Event::Checked(None) => self.state = State::Current,
                Event::Installed(version) => {
                    self.state = State::Ready {
                        version,
                        error: None,
                    }
                }
                Event::Failed(message, offer) => self.state = State::Failed { message, offer },
            }
            self.receiver = None;
        }
        changed
    }
    pub fn should_restart(&self) -> bool {
        matches!(self.state, State::Ready { error: None, .. })
    }
    pub fn restart(&mut self) {
        if let State::Ready { error, .. } = &mut self.state {
            // Restore the saved session instead of replaying --open/--repository arguments.
            match restart_application() {
                Err(failure) => {
                    *error = Some(format!(
                        "Updated successfully, but restart failed: {failure}. Restart Keyforge to finish."
                    ))
                }
                Ok(never) => match never {},
            }
        }
    }
}

// AppImage mounts its payload read-only. Replace/restart the outer image, not /tmp/.mount_*.
fn appimage_path() -> Option<PathBuf> {
    if cfg!(target_os = "linux") {
        std::env::var_os("APPIMAGE")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    } else {
        None
    }
}

fn restart_application() -> self_update::Result<std::convert::Infallible> {
    #[cfg(target_os = "linux")]
    if let Some(path) = appimage_path() {
        std::process::Command::new(path)
            .env_remove("APPDIR")
            .env_remove("APPIMAGE")
            .env_remove("ARGV0")
            .env("APPIMAGE_EXTRACT_AND_RUN", "1")
            .spawn()?;
        // Let the old runtime release its mount/extraction directory after this process exits.
        std::process::exit(0);
    }
    self_update::restart::restart_with(std::iter::empty::<String>())
}

fn updater() -> Result<github::Update, String> {
    github::Update::configure()
        .repo_owner("ctrl-alt-adrian")
        .repo_name("keyforge")
        .bin_name("keyforge")
        .current_version(VERSION)
        .timeout(Duration::from_secs(120))
        .no_confirm(true)
        .show_output(false)
        .build()
        .map_err(|error| error.to_string())
}

fn asset_name(version: &str) -> Result<String, String> {
    let target = self_update::get_target();
    if target == "x86_64-unknown-linux-gnu" && appimage_path().is_some() {
        return Ok(format!("Keyforge_{version}_amd64.AppImage.tar.gz"));
    }
    let extension = match target {
        "x86_64-unknown-linux-gnu" => "tar.gz",
        "aarch64-apple-darwin" | "x86_64-apple-darwin" | "x86_64-pc-windows-msvc" => "zip",
        _ => {
            return Err(format!(
                "Application updates are not published for {target}."
            ));
        }
    };
    Ok(format!("keyforge-{version}-{target}.{extension}"))
}

fn check(automatic: bool) -> Result<Event, String> {
    let directory = crate::persistence::data_directory()
        .map_err(|error| error.to_string())?
        .join("updates");
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not prepare update state: {error}"))?;
    let guard = self_update::check_interval::UpdateCheckGuard::new(
        directory.join("last-check"),
        CHECK_INTERVAL,
    );
    let cached = directory.join("available.json");
    if automatic && !guard.should_check().map_err(|error| error.to_string())? {
        match std::fs::read_to_string(&cached) {
            Ok(source) => {
                let mut offer: Option<Offer> = serde_json::from_str(&source).map_err(|error| {
                    format!(
                        "Could not restore update information: {error}. Check for updates again."
                    )
                })?;
                if let Some(candidate) = &offer
                    && !newer_stable_version(&candidate.version)?
                {
                    offer = None;
                }
                return Ok(Event::Checked(offer));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("Could not read update information: {error}")),
        }
    }
    let releases = match updater()?.get_latest_release() {
        Ok(releases) => releases,
        Err(self_update::Error::NotFound { .. }) => {
            crate::persistence::write_json(&cached, &Option::<Offer>::None)
                .map_err(|error| error.to_string())?;
            guard.record_check().map_err(|error| error.to_string())?;
            return Ok(Event::Checked(None));
        }
        Err(error) => return Err(format!("Could not check for updates: {error}")),
    };
    let mut offer = None;
    if let Some(release) = releases.latest() {
        let version = release.version();
        if newer_stable_version(version)? {
            let asset = asset_name(version)?;
            if !release.assets().iter().any(|item| item.name() == asset) {
                return Err(format!(
                    "Keyforge {version} has no update package for this platform yet. Try again later."
                ));
            }
            offer = Some(Offer {
                version: version.into(),
                notes: release.body().unwrap_or_default().into(),
            });
        }
    }
    crate::persistence::write_json(&cached, &offer).map_err(|error| error.to_string())?;
    guard.record_check().map_err(|error| error.to_string())?;
    Ok(Event::Checked(offer))
}

fn newer_stable_version(version: &str) -> Result<bool, String> {
    Ok(!version.contains(['-', '+'])
        && bump_is_greater(VERSION, version).map_err(|error| error.to_string())?)
}

fn install(offer: &Offer, sender: &SyncSender<Event>) -> Result<(), String> {
    if !newer_stable_version(&offer.version)? {
        return Err("This update is not newer than the running version.".into());
    }
    let asset = asset_name(&offer.version)?;
    let prefix = format!("keyforge-{}-{}", offer.version, self_update::get_target());
    let progress = sender.clone();
    let expected_version = format!("Keyforge {}", offer.version);
    let image = appimage_path();
    let verifying_image = image.is_some();
    let mut builder = github::Update::configure();
    builder
        .repo_owner("ctrl-alt-adrian")
        .repo_name("keyforge")
        .bin_name("keyforge")
        .current_version(VERSION)
        .release_tag(format!("v{}", offer.version))
        .asset_matcher(move |assets| assets.iter().find(|item| item.name() == asset).cloned())
        .verifying_keys([PUBLIC_KEY])
        .timeout(Duration::from_secs(300))
        .no_confirm(true)
        .check_install_path_writable(true)
        .show_output(false)
        .verify_binary(move |path| {
            let executable = if cfg!(target_os = "macos") {
                path.join("Contents/MacOS/keyforge")
            } else {
                path.to_path_buf()
            };
            let mut command = std::process::Command::new(executable);
            if verifying_image {
                command.env("APPIMAGE_EXTRACT_AND_RUN", "1");
            }
            let mut child = command
                .arg("--version")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .map_err(|error| self_update::Error::verification_rejected(error.to_string()))?;
            let deadline = std::time::Instant::now() + Duration::from_secs(30);
            while child.try_wait()?.is_none() {
                if std::time::Instant::now() >= deadline {
                    child.kill()?;
                    child.wait()?;
                    return Err(self_update::Error::verification_rejected(
                        "The new application did not answer --version within 30 seconds",
                    ));
                }
                thread::sleep(Duration::from_millis(25));
            }
            let output = child.wait_with_output()?;
            if output.status.success()
                && String::from_utf8_lossy(&output.stdout).trim() == expected_version
            {
                Ok(())
            } else {
                Err(self_update::Error::verification_rejected(
                    "The downloaded application version did not match the selected release",
                ))
            }
        })
        .progress_callback(move |downloaded, total| {
            let percent = total
                .filter(|total| *total > 0)
                .map(|total| ((downloaded.saturating_mul(100) / total).min(100)) as u8);
            // Progress is expendable; terminal events use a blocking send on this worker.
            let _ = progress.try_send(Event::Progress(percent));
        });
    if let Some(path) = image {
        builder
            .bin_install_path(path)
            .bin_path_in_archive(format!("Keyforge_{}_amd64.AppImage", offer.version));
    } else if cfg!(target_os = "macos") {
        builder.bundle_path_in_archive(format!("{prefix}/Keyforge.app"));
    } else {
        let binary = if cfg!(windows) {
            "keyforge.exe"
        } else {
            "keyforge"
        };
        builder.bin_path_in_archive(format!("{prefix}/{binary}"));
    }
    let status = builder
        .build()
        .and_then(|updater| updater.update())
        .map_err(|error| format!("Update was not installed: {error}"))?;
    if status.is_up_to_date() {
        return Err("No newer application was installed. Check for updates again.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Application, BindingDraft, Command, KeyPosition, workspace::Preferences};

    #[test]
    fn skipping_suppresses_only_that_version_without_losing_edits_or_the_offer() {
        let mut app = Application::sample().unwrap();
        app.dispatch(Command::SelectKey(Some(KeyPosition(0))))
            .unwrap();
        app.draft = Some(BindingDraft {
            behavior: crate::Behavior::Custom,
            parameters: vec!["&kp LC(".into()],
            reference: None,
        });
        let project = app.project.clone();
        app.updates.state = State::Available(Offer {
            version: "0.2.1".into(),
            notes: "A signed release".into(),
        });
        assert!(app.update_notification().is_some());
        app.dispatch(Command::SkipApplicationUpdate).unwrap();
        assert!(app.update_notification().is_none());
        assert_eq!(app.updates.offer().unwrap().version, "0.2.1");
        assert_eq!(app.project, project);
        assert_eq!(app.draft.as_ref().unwrap().source(), "&kp LC(");
        let saved = serde_json::to_string(&app.workspace.preferences).unwrap();
        app.workspace.preferences = serde_json::from_str(&saved).unwrap();
        app.workspace.reset();
        assert!(app.update_notification().is_none());
        app.updates.state = State::Available(Offer {
            version: "0.3.0".into(),
            notes: String::new(),
        });
        assert!(app.update_notification().is_some());
        let mut legacy = serde_json::to_value(&app.workspace.preferences).unwrap();
        legacy
            .as_object_mut()
            .unwrap()
            .remove("skipped_update_version");
        assert!(
            serde_json::from_value::<Preferences>(legacy)
                .unwrap()
                .skipped_update_version
                .is_none()
        );
    }

    #[test]
    fn a_stopped_install_worker_keeps_the_offer_retryable_without_restarting() {
        let (sender, receiver) = mpsc::sync_channel(8);
        let mut updates = Updates {
            state: State::Installing {
                offer: Offer {
                    version: "0.2.1".into(),
                    notes: String::new(),
                },
                percent: Some(30),
            },
            receiver: Some(receiver),
        };
        drop(sender);
        assert!(updates.poll());
        assert!(matches!(updates.state(), State::Failed { .. }));
        assert_eq!(updates.offer().unwrap().version, "0.2.1");
        assert!(!updates.busy());
        assert!(!updates.should_restart());
    }
}
