//! Every control in every state, for working on the look. Nothing here does
//! anything but change the gallery itself.
//!
//! ```text
//! cargo run -p vstretch-ui --example gallery -- --page 3 --light
//! ```
//!
//! The window opens without taking the focus. Controls animate and show their
//! focus ring only while it is active, so click it first.

use std::time::Duration;

use gpui::{
    App, Bounds, ClickEvent, Context, Entity, FocusHandle, FontWeight, IntoElement, Render,
    SharedString, Subscription, Window, WindowBounds, WindowOptions, div, prelude::*, px, size,
};
use vstretch_ui::{
    ActiveTheme, Assets, Button, Card, ChoiceRow, Dialog, Expander, FadeText, IconName, LinkButton,
    NavList, NumberInput, Page, PageHeader, Row, SectionLabel, Select, StretchSwitch, Switch,
    TITLE_BAR_HEIGHT, Theme, TitleBar, motion, theme,
};

const HELP: &str = "\
Usage: gallery [--page 1-5] [--dialog] [--dark | --light]

Without --dark or --light it follows Windows.";

const PAGES: [(IconName, &str); 5] = [
    (IconName::Presets, "Choices"),
    (IconName::Display, "Selects"),
    (IconName::Games, "Switches"),
    (IconName::Hotkeys, "Buttons"),
    (IconName::General, "Rows"),
];

const SIZES: [&str; 7] = [
    "1920 × 1440",
    "1600 × 1200",
    "1440 × 1080",
    "1280 × 960",
    "1152 × 864",
    "1024 × 768",
    "800 × 600",
];

struct Gallery {
    focus: FocusHandle,
    page: usize,
    size: usize,
    is_open: bool,
    selects: [usize; 3],
    switches: [bool; 2],
    listening: bool,
    clicks: usize,
    /// What the Stretch switch was asked, and what the pretended screen shows.
    asked: bool,
    stretched: bool,
    refuses: bool,
    dialog: Option<Fields>,
}

struct Fields {
    width: Entity<NumberInput>,
    height: Entity<NumberInput>,
    _typing: [Subscription; 2],
}

impl Gallery {
    fn new(page: usize, dialog: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        theme::follow_window(window, cx);
        cx.observe_window_appearance(window, |_, window, cx| theme::follow_window(window, cx))
            .detach();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut gallery = Self {
            focus,
            page,
            size: 0,
            is_open: false,
            selects: [0, 3, 0],
            switches: [true, false],
            listening: false,
            clicks: 0,
            asked: true,
            stretched: true,
            refuses: false,
            dialog: None,
        };
        if dialog {
            gallery.open_dialog(window, cx);
        }
        gallery
    }

    fn open_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let width = cx.new(|cx| NumberInput::new("Width", 1280, cx));
        let height = cx.new(|cx| NumberInput::new("Height", 768, cx));
        let typing = [&width, &height].map(|field| cx.subscribe(field, |_, _, _, cx| cx.notify()));
        window.focus(&gpui::Focusable::focus_handle(width.read(cx), cx), cx);
        width.update(cx, |field, cx| field.select_all(cx));
        self.dialog = Some(Fields {
            width,
            height,
            _typing: typing,
        });
        cx.notify();
    }

    fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Takes as long as a real screen, or changes its mind.
    fn flip(&mut self, cx: &mut Context<Self>) {
        if self.asked != self.stretched {
            return;
        }
        self.asked = !self.asked;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let screen = motion::BEFORE_SCREEN_CHANGE + Duration::from_millis(250);
            cx.background_executor().timer(screen).await;
            this.update(cx, |this, cx| {
                if this.refuses {
                    this.asked = this.stretched;
                } else {
                    this.stretched = this.asked;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let pages =
            NavList::new("pages", self.page).on_change(cx.processor(|this, page, _, cx| {
                this.page = page;
                cx.notify();
            }));
        let line = if self.stretched {
            "1920 × 1440"
        } else {
            "Native until a game opens"
        };
        let stretch = StretchSwitch::new("stretch", self.asked)
            .on_click(cx.processor(|this, (), _, cx| this.flip(cx)));
        div()
            .w(px(216.))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .justify_between()
            .px_2()
            .pb_2()
            .child(
                PAGES
                    .iter()
                    .fold(pages, |pages, (icon, title)| pages.item(*icon, *title)),
            )
            .child(
                div()
                    .p_2()
                    .child(
                        div()
                            .h(px(20.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .font_weight(FontWeight::MEDIUM)
                            .child("Stretch")
                            .child(stretch),
                    )
                    .child(
                        div()
                            .mt(px(2.))
                            .text_size(theme::CAPTION.0)
                            .line_height(theme::CAPTION.1)
                            .text_color(cx.theme().faint)
                            .child(FadeText::new("status", line)),
                    ),
            )
    }

    fn page(&self, cx: &mut Context<Self>) -> Page {
        let title = PAGES[self.page].1;
        let page = Page::new(title);
        let header = PageHeader::new(title);
        match self.page {
            0 => self.choices(page, header, cx),
            1 => self.selects(page.child(header), cx),
            2 => self.switches(page.child(header), cx),
            3 => self.buttons(page.child(header), cx),
            _ => self.rows(page.child(header)),
        }
    }

    fn choices(&self, page: Page, header: PageHeader, cx: &mut Context<Self>) -> Page {
        let custom = Button::new("custom", "Custom…")
            .on_click(cx.listener(|this, _, window, cx| this.open_dialog(window, cx)));
        let choice = |index: usize, note: Option<&'static str>, cx: &mut Context<Self>| {
            let row = ChoiceRow::new(
                ("size", index),
                SIZES[index % SIZES.len()],
                index == self.size,
            )
            .on_choose(cx.processor(move |this, (), _, cx| {
                this.size = index;
                cx.notify();
            }));
            match note {
                Some(note) => row.note(note),
                None => row,
            }
        };
        let missing = Expander::new(
            "missing",
            "9 sizes your monitor doesn’t offer",
            "Add one in NVIDIA Control Panel and it shows up above.",
            self.is_open,
        )
        .on_toggle(cx.processor(|this, open, _, cx| {
            this.is_open = open;
            cx.notify();
        }));
        let missing = (0..9).fold(missing, |row, index| {
            row.item(SIZES[index % SIZES.len()], "4:3")
        });
        page.child(header.action(custom))
            .child(SectionLabel::new("4:3, looks 33% wider").first())
            .child(Card::new().children((0..7).map(|index| choice(index, None, cx))))
            .child(SectionLabel::new("With notes, and a card of one"))
            .child(Card::new().children((7..9).map(|index| choice(index, Some("Only 75 Hz"), cx))))
            .child(
                div()
                    .pt(px(26.))
                    .child(Card::new().child(choice(9, None, cx))),
            )
            .child(div().pt(px(26.)).child(Card::new().child(missing)))
    }

    fn selects(&self, page: Page, cx: &mut Context<Self>) -> Page {
        let native = [
            "Automatic (2560 × 1440)",
            "1920 × 1080",
            "1600 × 900",
            "1366 × 768",
        ];
        let native = native.into_iter().chain(["1360 × 768"]);
        let rates = ["Automatic (180 Hz)", "165 Hz", "144 Hz", "120 Hz", "60 Hz"];
        let many = (0..30).map(|step| SharedString::from(format!("{} Hz", 240 - step * 6)));
        let select = |index: usize, label: &'static str, options: Vec<SharedString>| {
            Select::new(("select", index), label, options, self.selects[index])
        };
        let native = select(0, "Native", native.map(Into::into).collect())
            .on_change(sets(cx, |this, value| this.selects[0] = value));
        let long = select(1, "Long list", many.collect())
            .on_change(sets(cx, |this, value| this.selects[1] = value));
        let low = select(2, "Near the bottom", rates.map(Into::into).into())
            .on_change(sets(cx, |this, value| this.selects[2] = value));
        let off = Select::new("off", "Disabled", vec!["Automatic (180 Hz)".into()], 0);
        page.child(
            Card::new()
                .child(
                    Row::new("Native resolution")
                        .detail("What your screen goes back to.")
                        .child(native),
                )
                .child(Row::new("Disabled").child(off.disabled(true))),
        )
        .child(SectionLabel::new("More than fits"))
        .child(
            Card::new()
                .child(Row::new("Long list").child(long))
                .child(Row::new("Between").detail("Pushes the last one down."))
                .child(Row::new("Near the bottom").child(low)),
        )
    }

    fn switches(&self, page: Page, cx: &mut Context<Self>) -> Page {
        let [first, second] = self.switches;
        page.child(
            Card::new()
                .child(
                    Row::new("Stretch when a game opens")
                        .detail("Goes native when the game closes.")
                        .child(
                            Switch::new("first", "First", first)
                                .on_change(sets(cx, |this, value| this.switches[0] = value)),
                        ),
                )
                .child(
                    Row::new("Go native on Alt+Tab")
                        .detail("Stretches again when you return to the game.")
                        .child(
                            Switch::new("second", "Second", second)
                                .disabled(!first)
                                .on_change(sets(cx, |this, value| this.switches[1] = value)),
                        ),
                ),
        )
        .child(SectionLabel::new("Disabled, on and off"))
        .child(
            Card::new()
                .child(Row::new("On").child(Switch::new("on", "On", true).disabled(true)))
                .child(Row::new("Off").child(Switch::new("off", "Off", false).disabled(true))),
        )
        .child(SectionLabel::new("The Stretch switch"))
        .child(
            Card::new().child(
                Row::new("Refuse the next change")
                    .detail("The knob comes back without turning orange.")
                    .child(
                        Switch::new("refuse", "Refuse", self.refuses)
                            .on_change(sets(cx, |this, value| this.refuses = value)),
                    ),
            ),
        )
    }

    fn count(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.clicks += 1;
        cx.notify();
    }

    fn buttons(&self, page: Page, cx: &mut Context<Self>) -> Page {
        let listen = if self.listening {
            Button::new("keys", "Press the keys…").min_width(px(128.))
        } else {
            Button::new("keys", "Ctrl+Alt+S")
        };
        let listen = listen
            .listening(self.listening)
            .on_click(cx.listener(|this, _, _, cx| {
                this.listening = !this.listening;
                cx.notify();
            }));
        page.child(
            Card::new()
                .child(
                    Row::new("Plain")
                        .detail(format!("Clicked {} times.", self.clicks))
                        .child(Button::new("off", "Disabled").disabled(true))
                        .child(
                            Button::new("plain", "Check for updates")
                                .on_click(cx.listener(Self::count)),
                        ),
                )
                .child(
                    Row::new("Stretch or go native")
                        .detail(if self.listening {
                            "Esc cancels."
                        } else {
                            "Click the keys to change them."
                        })
                        .child(LinkButton::new("reset", "Reset").on_click(cx.listener(Self::count)))
                        .child(listen),
                )
                .child(
                    Row::new("Report a problem")
                        .detail("Copies your GPU and display details to paste on GitHub.")
                        .child(
                            Button::new("copy", "Copy details").on_click(cx.listener(Self::count)),
                        ),
                ),
        )
    }

    fn rows(&self, page: Page) -> Page {
        page.child(
            Card::new()
                .child(Row::new("Only a title"))
                .child(Row::new("With a value").value("Running"))
                .child(
                    Row::new("With both")
                        .detail("And a second line.")
                        .value("Not found"),
                ),
        )
        .child(SectionLabel::new("Dimmed"))
        .child(
            Card::new().child(
                Row::new("Stretch or go native")
                    .detail(
                        "A line that is much too long for one row, so it goes on below itself \
                         and the row grows with it.",
                    )
                    .dimmed(true)
                    .child(LinkButton::new("reset", "Reset"))
                    .child(Button::new("keys", "Ctrl+Alt+S")),
            ),
        )
    }

    fn dialog(&self, fields: &Fields, cx: &mut Context<Self>) -> Dialog {
        let theme = cx.theme();
        let size = fields
            .width
            .read(cx)
            .value()
            .zip(fields.height.read(cx).value());
        let line = match size {
            Some((width, height)) => format!("{width} × {height}, looks 7% wider"),
            None => "Type a width and a height.".into(),
        };
        Dialog::new("custom", "Custom resolution")
            .on_dismiss(cx.processor(|this, (), window, cx| this.close_dialog(window, cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(fields.width.clone())
                    .child(div().text_color(theme.faint).child("×"))
                    .child(fields.height.clone()),
            )
            .child(
                div()
                    .mt(px(10.))
                    .mb(px(18.))
                    .min_h(px(36.))
                    .text_size(theme::CAPTION.0)
                    .line_height(theme::CAPTION.1)
                    .text_color(theme.faint)
                    .child(line),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("cancel", "Cancel").on_click(
                            cx.listener(|this, _, window, cx| this.close_dialog(window, cx)),
                        ),
                    )
                    .child(
                        Button::new("use", "Use")
                            .primary()
                            .disabled(size.is_none())
                            .on_click(
                                cx.listener(|this, _, window, cx| this.close_dialog(window, cx)),
                            ),
                    ),
            )
    }
}

/// A handler that keeps the new value.
fn sets<T: 'static>(
    cx: &Context<Gallery>,
    set: fn(&mut Gallery, T),
) -> impl Fn(T, &mut Window, &mut App) + use<T> {
    let gallery = cx.entity();
    move |value, _, cx| {
        gallery.update(cx, |this, cx| {
            set(this, value);
            cx.notify();
        });
    }
}

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let dialog = self.dialog.as_ref().map(|fields| self.dialog(fields, cx));
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.frame)
            .text_color(theme.text)
            .font_family(theme::FONT)
            .font_features(theme::font_features())
            .text_size(theme::BODY.0)
            .line_height(theme::BODY.1)
            .track_focus(&self.focus)
            .child(TitleBar)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .child(self.sidebar(cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .pr_2()
                            .pb_2()
                            .flex()
                            .child(self.page(cx)),
                    )
                    .children(dialog),
            )
    }
}

fn open(page: usize, dialog: bool, pinned: Option<Theme>, cx: &mut App) -> anyhow::Result<()> {
    vstretch_ui::init(cx)?;
    if let Some(theme) = pinned {
        theme::pin(theme, cx);
    }
    let bounds = Bounds::centered(None, size(px(780.), px(TITLE_BAR_HEIGHT + 448.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitleBar::options("vstretch gallery")),
        focus: false,
        ..WindowOptions::default()
    };
    cx.on_window_closed(|cx, _| cx.quit()).detach();
    let window = cx.open_window(options, move |window, cx| {
        cx.new(|cx| Gallery::new(page, dialog, window, cx))
    });
    cx.spawn(async move |cx| {
        if let Err(error) = window.await {
            eprintln!("The gallery can't open: {error:#}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
    Ok(())
}

pub fn main() {
    let mut page = 1;
    let mut dialog = false;
    let mut pinned = None;
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--dark" => pinned = Some(Theme::dark()),
            "--light" => pinned = Some(Theme::light()),
            "--dialog" => dialog = true,
            "--page" => {
                page = arguments
                    .next()
                    .and_then(|page| page.parse().ok())
                    .unwrap_or(0);
            }
            _ => page = 0,
        }
    }
    if !(1..=PAGES.len()).contains(&page) {
        eprintln!("{HELP}");
        std::process::exit(2);
    }
    gpui_platform::application()
        .with_assets(Assets)
        .run(move |cx| {
            if let Err(error) = open(page - 1, dialog, pinned, cx) {
                eprintln!("The gallery can't open: {error:#}");
                cx.quit();
            }
        });
}
