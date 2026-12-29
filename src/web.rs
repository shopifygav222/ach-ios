//! The web view that fills the screen.

use objc2::{
    MainThreadMarker, MainThreadOnly, extern_class, extern_methods, msg_send,
    rc::{Allocated, Retained},
};
use objc2_core_foundation::CGRect;
use objc2_foundation::{NSObject, NSURL, NSURLRequest, NSUserDefaults, ns_string};
use objc2_ui_kit::{
    UIColor, UIResponder, UIScrollView, UIScrollViewContentInsetAdjustmentBehavior, UIView,
    UIViewAutoresizing, UIWindow,
};
use objc2_web_kit::WKWebViewConfiguration;

use crate::{
    notice,
    screen::{BACKGROUND, Screen},
};

extern_class!(
    /// `objc2-web-kit` knows this class only as it is on the Mac. This is the iPhone's, with the
    /// calls the app makes.
    #[unsafe(super(UIView, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WKWebView"]
    struct WebView;
);

impl WebView {
    extern_methods!(
        #[unsafe(method(initWithFrame:configuration:))]
        #[unsafe(method_family = init)]
        fn init(
            this: Allocated<Self>,
            frame: CGRect,
            configuration: &WKWebViewConfiguration,
        ) -> Retained<Self>;

        #[unsafe(method(scrollView))]
        fn scroll_view(&self) -> Retained<UIScrollView>;

        /// From iOS 15.0.
        #[unsafe(method(setUnderPageBackgroundColor:))]
        fn set_under_page_background(&self, color: Option<&UIColor>);

        #[unsafe(method(loadRequest:))]
        fn load(&self, request: &NSURLRequest) -> Option<Retained<NSObject>>;
    );
}

/// Shows the server's page, in place of whatever the window showed.
pub fn open(window: &UIWindow, mtm: MainThreadMarker) {
    let address = NSUserDefaults::standardUserDefaults().stringForKey(ns_string!("server"));
    let Some(url) = address.as_deref().and_then(NSURL::URLWithString) else {
        let text = "This build cannot ask for the server's address yet.";
        window.setRootViewController(Some(&notice::screen("No server", text, vec![], mtm)));
        return;
    };

    let (screen, view) = Screen::new(mtm);
    let web = web_view(view.bounds(), mtm);
    view.addSubview(&web);
    window.setRootViewController(Some(&screen));
    web.load(&NSURLRequest::requestWithURL(&url));
}

fn web_view(frame: CGRect, mtm: MainThreadMarker) -> Retained<WebView> {
    let configuration = unsafe { WKWebViewConfiguration::new(mtm) };
    // Videos play where they are in the page. The iPhone's default is full screen only.
    let () = unsafe { msg_send![&configuration, setAllowsInlineMediaPlayback: true] };

    let web = WebView::init(WebView::alloc(mtm), frame, &configuration);
    web.setAutoresizingMask(UIViewAutoresizing::FlexibleWidth | UIViewAutoresizing::FlexibleHeight);
    // No white frame before the first page is drawn, nor around it.
    let dark = BACKGROUND.ui();
    web.setOpaque(false);
    web.setBackgroundColor(Some(&dark));
    web.set_under_page_background(Some(&dark));
    let scroll = web.scroll_view();
    scroll.setBackgroundColor(Some(&dark));
    // Every page gets the whole screen, and says itself what must stay clear of the clock and the home
    // bar (viewport-fit=cover). Left to WebKit, the first page is laid out too short, as seen on
    // iOS 26.2: it makes room for both and keeps it when the page then says that it needs none.
    scroll.setContentInsetAdjustmentBehavior(UIScrollViewContentInsetAdjustmentBehavior::Never);
    // WebKit makes every page bounce, also one that has nothing to scroll.
    scroll.setAlwaysBounceVertical(false);
    web
}
