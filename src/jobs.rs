//! Background jobs started by the event loop. Each runs on its own thread
//! and reports back through the event sink.

use std::sync::Arc;

use crate::app::{EventSink, UserEvent};
use crate::cli::Cli;
use crate::detect::{self, DetectPlan};
use crate::download::{self, DownloadPlan};
use crate::release::{self, Asset, Release};
use crate::setup::SetupEvent;
use crate::update::install::{self, DownloadOutcome};
use crate::update::{self, UpdateEvent};

pub fn detect(plan: DetectPlan, send: &EventSink) {
    let send = Arc::clone(send);
    detect::spawn(plan, move |result| {
        send(UserEvent::Setup(SetupEvent::Detected(result)));
    });
}

pub fn download_werbot(plan: DownloadPlan, send: &EventSink) {
    let send = Arc::clone(send);
    std::thread::spawn(move || {
        let agent = release::github_agent();
        let result = download::run(&plan, &agent, |path| {
            Cli::new(path.to_path_buf()).version_timeout(detect::PROBE_TIMEOUT)
        });
        send(UserEvent::Setup(SetupEvent::Downloaded(result)));
    });
}

pub fn check_update(send: &EventSink) {
    let send = Arc::clone(send);
    std::thread::spawn(move || {
        let result = update::Selection::host().and_then(|selection| {
            update::check(
                &release::github_agent(),
                release::APP_API_LATEST,
                env!("CARGO_PKG_VERSION"),
                selection,
            )
        });
        send(UserEvent::Update(UpdateEvent::Checked(result)));
    });
}

pub fn download_update(release: Release, asset: Asset, send: &EventSink) {
    let send = Arc::clone(send);
    std::thread::spawn(move || {
        let agent = release::github_agent();
        let result =
            install::save(&agent, &release, &asset, &install::download_dir()).map(|saved| {
                let launch_error = install::launch(&saved).err();
                DownloadOutcome {
                    saved,
                    launch_error,
                }
            });
        send(UserEvent::Update(UpdateEvent::Downloaded(result)));
    });
}
