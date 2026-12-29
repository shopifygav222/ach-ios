//! The start: iOS hands the app its place on the screen, the app puts its first screen there.

use std::cell::OnceCell;

use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::{Allocated, Retained},
    runtime::Bool,
};
use objc2_foundation::{NSDictionary, NSObject, NSObjectProtocol, NSUserActivity, ns_string};
use objc2_ui_kit::{
    UIApplicationShortcutItem, UIResponder, UIScene, UISceneConnectionOptions, UISceneDelegate,
    UISceneSession, UIWindow, UIWindowScene, UIWindowSceneDelegate,
};

use crate::{address, crash, moment, screen::BACKGROUND, web::WebScreen};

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
        fn will_connect(&self, scene: &UIScene, session: &UISceneSession, options: &UISceneConnectionOptions) {
            let Some(scene) = scene.downcast_ref::<UIWindowScene>() else { return };
            let mtm = self.mtm();
            let window = UIWindow::initWithWindowScene(UIWindow::alloc(mtm), scene);
            window.setBackgroundColor(Some(&BACKGROUND.ui()));
            let _ = self.ivars().set(window.clone()); // the window is gone when nobody holds it
            // Only in the checks' own build: fail on request, to see that the note is kept.
            #[cfg(debug_assertions)]
            assert!(!std::env::args().any(|a| a == "-panic"), "asked to");

            let state = session.stateRestorationActivity().and_then(|activity| activity.userInfo());
            let change = options.shortcutItem().is_some();
            if let Some(note) = crash::note() {
                let next = window.clone();
                let go_on = move || first_screen(&next, None, false, mtm);
                window.setRootViewController(Some(&crash::screen(note, go_on, mtm)));
                window.makeKeyAndVisible();
            } else {
                first_screen(&window, state, change, mtm);
            }
            moment("its window is there");
        }

        #[unsafe(method(sceneDidBecomeActive:))]
        fn in_front(&self, _scene: &UIScene) {
            if let Some(web) = self.web() {
                web.came_back();
            }
        }

        /// Asked when the app leaves the screen. iOS hands it back at the next start if it ended the
        /// app itself, not if the app was swiped away.
        #[unsafe(method_id(stateRestorationActivityForScene:))]
        fn state(&self, _scene: &UIScene) -> Option<Retained<NSUserActivity>> {
            let note = self.web().and_then(|web| web.leave_note());
            note.map(|note| {
                let activity = NSUserActivity::initWithActivityType(NSUserActivity::alloc(), ns_string!("page"));
                unsafe { activity.setUserInfo(Some(note.cast_unchecked())) };
                activity
            })
        }
    }

    unsafe impl UIWindowSceneDelegate for SceneDelegate {
        /// Press and hold the app's icon: "Change server address" is all there is (Info.plist).
        #[unsafe(method(windowScene:performActionForShortcutItem:completionHandler:))]
        fn shortcut(
            &self,
            _scene: &UIWindowScene,
            _item: &UIApplicationShortcutItem,
            done: &block2::DynBlock<dyn Fn(Bool)>,
        ) {
            if let Some(web) = self.web() {
                web.change_address();
            }
            done.call((Bool::YES,));
        }
    }
);

impl SceneDelegate {
    fn web(&self) -> Option<Retained<WebScreen>> {
        self.ivars().get()?.rootViewController()?.downcast::<WebScreen>().ok()
    }
}

/// The server's page, or before all else the question where that is.
fn first_screen(
    window: &Retained<UIWindow>,
    state: Option<Retained<NSDictionary>>,
    change: bool,
    mtm: MainThreadMarker,
) {
    if let Some(site) = address::saved() {
        let web = WebScreen::new(site, state, mtm);
        window.setRootViewController(Some(&web));
        window.makeKeyAndVisible();
        if change {
            web.change_address();
        }
        return;
    }
    let next = window.clone();
    let done = move |site| {
        address::save(&site);
        first_screen(&next, None, false, mtm);
    };
    let (screen, field) = address::screen(None, done, mtm);
    window.setRootViewController(Some(&screen));
    window.makeKeyAndVisible();
    field.becomeFirstResponder();
}
