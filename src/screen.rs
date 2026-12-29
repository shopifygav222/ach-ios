//! What every screen of the app has in common: dark from the first frame, and upright.

use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained};
use objc2_foundation::NSObject;
use objc2_ui_kit::{UIColor, UIInterfaceOrientationMask, UIResponder, UIView, UIViewController};

define_class!(
    #[unsafe(super(UIViewController, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "Screen"]
    pub struct Screen;

    impl Screen {
        #[unsafe(method(supportedInterfaceOrientations))]
        fn orientations(&self) -> UIInterfaceOrientationMask {
            UIInterfaceOrientationMask::Portrait
        }
    }
);

impl Screen {
    /// An empty dark screen, and the view to put things into.
    pub fn new(mtm: MainThreadMarker) -> (Retained<Self>, Retained<UIView>) {
        let this = Self::alloc(mtm).set_ivars(());
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        let view = this.view().expect("a view controller makes its view");
        view.setBackgroundColor(Some(&BACKGROUND.ui()));
        (this, view)
    }
}

pub struct Color(u8, u8, u8);

/// The same color as `LaunchColor` in the asset catalog, which iOS shows before the app runs.
pub const BACKGROUND: Color = Color(0x14, 0x14, 0x13);
pub const PANEL: Color = Color(0x1e, 0x1d, 0x1b);
pub const TEXT: Color = Color(0xee, 0xea, 0xe3);
pub const ACCENT: Color = Color(0xe0, 0xb0, 0x58);
pub const ON_ACCENT: Color = Color(0x22, 0x18, 0x05);

impl Color {
    pub fn ui(&self) -> Retained<UIColor> {
        let part = |v: u8| f64::from(v) / 255.0;
        UIColor::colorWithRed_green_blue_alpha(part(self.0), part(self.1), part(self.2), 1.0)
    }
}
