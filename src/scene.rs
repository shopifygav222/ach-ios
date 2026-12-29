//! The start: iOS hands the app its place on the screen, the app puts its first screen there.

use std::cell::OnceCell;

use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::{Allocated, Retained},
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSString};
use objc2_ui_kit::{
    UIPasteboard, UIResponder, UIScene, UISceneConnectionOptions, UISceneDelegate, UISceneSession, UIWindow,
    UIWindowScene, UIWindowSceneDelegate,
};

use crate::{crash, notice, screen::BACKGROUND, web};

define_class!(
    /// Named in Info.plist (`UISceneDelegateClassName`).
    #[unsafe(super(UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SceneDelegate"]
    #[ivars = OnceCell<Retained<UIWindow>>]
    pub struct SceneDelegate;

    impl SceneDelegate {
        #[unsafe(method_id(init))]
        fn init(this: Allocated<Self>) -> Retained<Self> {
            let this = this.set_ivars(OnceCell::new());
            unsafe { msg_send![super(this), init] }
        }
    }

    unsafe impl NSObjectProtocol for SceneDelegate {}

    unsafe impl UISceneDelegate for SceneDelegate {
        #[unsafe(method(scene:willConnectToSession:options:))]
        fn will_connect(
            &self,
            scene: &UIScene,
            _session: &UISceneSession,
            _options: &UISceneConnectionOptions,
        ) {
            let Some(scene) = scene.downcast_ref::<UIWindowScene>() else { return };
            let mtm = self.mtm();
            let window = UIWindow::initWithWindowScene(UIWindow::alloc(mtm), scene);
            window.setBackgroundColor(Some(&BACKGROUND.ui()));
            // Only in the checks' own build: fail on request, to see that the note is kept.
            #[cfg(debug_assertions)]
            assert!(!std::env::args().any(|a| a == "-panic"), "asked to");
            match crash::note() {
                Some(note) => show_crash(&window, note, mtm),
                None => web::open(&window, mtm),
            }
            window.makeKeyAndVisible();
            let _ = self.ivars().set(window); // the window is gone when nobody holds it
        }
    }

    unsafe impl UIWindowSceneDelegate for SceneDelegate {}
);

fn show_crash(window: &Retained<UIWindow>, note: String, mtm: MainThreadMarker) {
    let copied = note.clone();
    let next = window.clone();
    let screen = notice::screen(
        "The app stopped by itself last time",
        &note,
        vec![
            (
                "Copy",
                Box::new(move |button| {
                    let text = NSString::from_str(&copied);
                    unsafe { UIPasteboard::generalPasteboard().setString(Some(&text)) };
                    notice::relabel(button, "Copied");
                }),
            ),
            (
                "Continue",
                Box::new(move |_| {
                    crash::forget();
                    web::open(&next, mtm);
                }),
            ),
        ],
        mtm,
    );
    window.setRootViewController(Some(&screen));
}
