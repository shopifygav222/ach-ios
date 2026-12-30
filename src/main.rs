//! An iPhone app around one web page: a full-screen web view that opens the server it is told to.
//! Nothing about that server is in here; the address lives on the phone.

mod address;
mod crash;
mod dialog;
mod download;
mod names;
mod scene;
mod screen;
mod site;
mod web;

use std::{
    fs,
    io::Write,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use objc2::{ClassType, MainThreadMarker, MainThreadOnly, define_class};
use objc2_foundation::{NSHomeDirectory, NSObject, NSObjectProtocol, NSSet, NSString};
use objc2_ui_kit::{
    UIApplication, UIApplicationDelegate, UIInterfaceOrientationMask, UIResponder, UISceneSession, UIWindow,
};

define_class!(
    #[unsafe(super(UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AppDelegate"]
    struct AppDelegate;

    unsafe impl NSObjectProtocol for AppDelegate {}

    unsafe impl UIApplicationDelegate for AppDelegate {
        /// The app starts upright (Info.plist) and its screens stay upright (`Screen`). This lets
        /// the one thing that may turn do so: a video that iOS shows full screen.
        #[unsafe(method(application:supportedInterfaceOrientationsForWindow:))]
        fn orientations(
            &self,
            _app: &UIApplication,
            _window: Option<&UIWindow>,
        ) -> UIInterfaceOrientationMask {
            UIInterfaceOrientationMask::AllButUpsideDown
        }

        /// The app is swiped away in the app switcher, and still runs.
        #[unsafe(method(applicationWillTerminate:))]
        fn ends(&self, _app: &UIApplication) {
            moment("the app is told that it ends");
            scene::forget();
        }

        /// It was swiped away. If it did not run then, iOS says so at the next start.
        #[unsafe(method(application:didDiscardSceneSessions:))]
        fn swiped_away(&self, app: &UIApplication, _windows: &NSSet<UISceneSession>) {
            moment("the app is told that it was swiped away");
            scene::forget();
            scene::begin_anew(app);
        }
    }
);

/// A file in the app's own Library folder.
fn library(name: &str) -> PathBuf {
    PathBuf::from(NSHomeDirectory().to_string()).join("Library").join(name)
}

/// For the checks: what happened, and when. The real app writes nothing down.
fn moment(what: &str) {
    if cfg!(debug_assertions) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64();
        let file = fs::OpenOptions::new().create(true).append(true).open(library("moments.txt"));
        let _ = file.and_then(|mut file| writeln!(file, "moment {now:.3} {what}"));
    }
}

fn main() {
    moment("the program runs");
    crash::keep_notes();
    let mtm = MainThreadMarker::new().expect("main runs on the main thread");
    // iOS looks this class up by the name in Info.plist; asking for it here makes it known.
    let _ = scene::SceneDelegate::class();
    UIApplication::main(None, Some(&NSString::from_class(AppDelegate::class())), mtm);
}
