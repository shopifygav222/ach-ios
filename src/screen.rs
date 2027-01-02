//! What the app's own screens are made of: dark from the first frame, and the system's own fonts and
//! buttons.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_foundation::{NSArray, NSString};
use objc2_ui_kit::{
    NSLayoutConstraint, UIAction, UIButton, UIButtonConfiguration, UIButtonConfigurationSize, UIColor,
    UIContentSizeCategoryAccessibilityMedium, UIContentSizeCategoryAdjusting, UIFont, UIFontTextStyle,
    UIFontTextStyleBody, UIFontTextStyleTitle2, UILabel, UILayoutConstraintAxis, UILayoutPriorityDefaultLow,
    UILayoutPriorityRequired, UIScrollView, UIScrollViewContentInsetAdjustmentBehavior, UIStackView, UIView,
    UIViewController,
};

/// An empty dark screen, and the view to put things into.
pub fn empty(mtm: MainThreadMarker) -> (Retained<UIViewController>, Retained<UIView>) {
    let screen = UIViewController::new(mtm);
    let view = screen.view().expect("a view controller makes its view");
    view.setBackgroundColor(Some(&BACKGROUND.ui()));
    (screen, view)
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

/// Where the parts of a screen stand.
pub enum Place {
    Top,
    Middle,
    /// The part that can grow takes what is left.
    Fill,
}

/// Puts the parts under each other, clear of the clock, the home bar and the keyboard. What has no room
/// there, as on a small phone held sideways, can be scrolled to.
pub fn column(view: &UIView, parts: Vec<Retained<UIView>>, place: Place, mtm: MainThreadMarker) {
    // Letters grow with the phone's text size, up to where the smallest iPhone still has room.
    view.setMaximumContentSizeCategory(Some(unsafe { UIContentSizeCategoryAccessibilityMedium }));
    let stack =
        UIStackView::initWithArrangedSubviews(UIStackView::alloc(mtm), &NSArray::from_retained_slice(&parts));
    stack.setAxis(UILayoutConstraintAxis::Vertical);
    stack.setSpacing(16.0);
    stack.setTranslatesAutoresizingMaskIntoConstraints(false);
    let room = UIScrollView::new(mtm);
    room.setContentInsetAdjustmentBehavior(UIScrollViewContentInsetAdjustmentBehavior::Never);
    room.setTranslatesAutoresizingMaskIntoConstraints(false);
    room.addSubview(&stack);
    view.addSubview(&room);

    let safe = view.safeAreaLayoutGuide();
    let (all, seen) = (room.contentLayoutGuide(), room.frameLayoutGuide());
    // As high as what is seen, and higher only if the parts need it.
    let fits = all.heightAnchor().constraintEqualToAnchor(&seen.heightAnchor());
    fits.setPriority(UILayoutPriorityDefaultLow);
    let mut rules = vec![
        room.leadingAnchor().constraintEqualToAnchor(&view.leadingAnchor()),
        room.trailingAnchor().constraintEqualToAnchor(&view.trailingAnchor()),
        room.topAnchor().constraintEqualToAnchor(&safe.topAnchor()),
        room.bottomAnchor().constraintEqualToAnchor(&view.keyboardLayoutGuide().topAnchor()),
        all.widthAnchor().constraintEqualToAnchor(&seen.widthAnchor()),
        all.heightAnchor().constraintGreaterThanOrEqualToAnchor(&seen.heightAnchor()),
        fits,
        stack.topAnchor().constraintGreaterThanOrEqualToAnchor_constant(&all.topAnchor(), 24.0),
        stack.bottomAnchor().constraintLessThanOrEqualToAnchor_constant(&all.bottomAnchor(), -16.0),
        match place {
            Place::Top => stack.topAnchor().constraintEqualToAnchor_constant(&all.topAnchor(), 24.0),
            Place::Middle => stack.centerYAnchor().constraintEqualToAnchor(&all.centerYAnchor()),
            Place::Fill => stack.heightAnchor().constraintEqualToAnchor_constant(&all.heightAnchor(), -40.0),
        },
    ];
    rules.extend(across(&stack, view, 20.0));
    NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&rules), mtm);
}

/// From side to side with that much air, but not wider than on the largest phone held upright: held
/// sideways it stands in the middle.
pub fn across(part: &UIView, view: &UIView, air: f64) -> [Retained<NSLayoutConstraint>; 4] {
    let safe = view.safeAreaLayoutGuide();
    let (width, sides) = (part.widthAnchor(), -2.0 * air);
    // Stronger than what the texts in it would like: a long line wants to be on one.
    let wide = width.constraintEqualToAnchor_constant(&safe.widthAnchor(), sides);
    wide.setPriority(UILayoutPriorityRequired - 1.0);
    [
        part.centerXAnchor().constraintEqualToAnchor(&safe.centerXAnchor()),
        width.constraintLessThanOrEqualToAnchor_constant(&safe.widthAnchor(), sides),
        width.constraintLessThanOrEqualToConstant(420.0),
        wide,
    ]
}

/// Scrolls a part of a column into sight, if it is not.
pub fn reveal(part: &UIView) {
    let mut above = part.superview();
    while let Some(view) = above {
        if let Some(room) = view.downcast_ref::<UIScrollView>() {
            room.layoutIfNeeded();
            room.scrollRectToVisible_animated(room.convertRect_fromView(part.bounds(), Some(part)), true);
            return;
        }
        above = view.superview();
    }
}

pub fn heading(text: &str, mtm: MainThreadMarker) -> Retained<UILabel> {
    label(text, unsafe { UIFontTextStyleTitle2 }, mtm)
}

pub fn paragraph(text: &str, mtm: MainThreadMarker) -> Retained<UILabel> {
    label(text, unsafe { UIFontTextStyleBody }, mtm)
}

fn label(text: &str, style: &UIFontTextStyle, mtm: MainThreadMarker) -> Retained<UILabel> {
    let label = UILabel::new(mtm);
    label.setText(Some(&NSString::from_str(text)));
    label.setNumberOfLines(0);
    label.setAdjustsFontForContentSizeCategory(true);
    unsafe {
        label.setFont(Some(&UIFont::preferredFontForTextStyle(style)));
        label.setTextColor(Some(&TEXT.ui()));
    }
    label
}

pub fn button(
    label: &str,
    main: bool,
    tap: impl Fn(&UIButton) + 'static,
    mtm: MainThreadMarker,
) -> Retained<UIButton> {
    let look = if main {
        let look = UIButtonConfiguration::filledButtonConfiguration(mtm);
        look.setBaseBackgroundColor(Some(&ACCENT.ui()));
        look.setBaseForegroundColor(Some(&ON_ACCENT.ui()));
        look
    } else {
        let look = UIButtonConfiguration::grayButtonConfiguration(mtm);
        look.setBaseForegroundColor(Some(&TEXT.ui()));
        look
    };
    look.setTitle(Some(&NSString::from_str(label)));
    look.setButtonSize(UIButtonConfigurationSize::Large);
    let action = action(
        move |action| {
            if let Some(button) = action.sender().and_then(|s| s.downcast::<UIButton>().ok()) {
                tap(&button);
            }
        },
        mtm,
    );
    UIButton::buttonWithConfiguration_primaryAction(&look, Some(&action))
}

/// What a button or a field does. It may replace the screen it is on: the action, and with it
/// this closure, is kept until it is done.
pub fn action(run: impl Fn(&UIAction) + 'static, mtm: MainThreadMarker) -> Retained<UIAction> {
    let run = RcBlock::new(move |action: NonNull<UIAction>| {
        if let Some(action) = unsafe { Retained::retain(action.as_ptr()) } {
            run(&action);
        }
    });
    unsafe { UIAction::actionWithHandler(RcBlock::as_ptr(&run), mtm) }
}

pub fn relabel(button: &UIButton, label: &str) {
    change(button, |look| look.setTitle(Some(&NSString::from_str(label))));
}

/// Turns the system's small wheel on a button, which then takes no taps.
pub fn busy(button: &UIButton, busy: bool) {
    change(button, |look| look.setShowsActivityIndicator(busy));
    button.setUserInteractionEnabled(!busy);
}

fn change(button: &UIButton, how: impl Fn(&UIButtonConfiguration)) {
    if let Some(look) = button.configuration() {
        how(&look);
        button.setConfiguration(Some(&look));
    }
}
