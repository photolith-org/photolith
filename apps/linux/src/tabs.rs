// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Panel group tab strip with overflow dropdown driven by `photolith::fit_tabs`.

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use photolith::{Panel, PanelEntry, TabGap};

use crate::canvas::narrow;
use crate::icon;
use crate::style::class;

mod imp {
    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;
    use photolith::{Want, fit_tabs, tabs_width};

    use crate::metrics::TAB_LEAST;

    #[derive(Default)]
    pub(crate) struct TabsLayout;

    #[glib::object_subclass]
    impl ObjectSubclass for TabsLayout {
        const NAME: &'static str = "PhotolithTabsLayout";
        type Type = super::TabsLayout;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for TabsLayout {}

    impl LayoutManagerImpl for TabsLayout {
        fn measure(
            &self,
            widget: &gtk::Widget,
            orientation: gtk::Orientation,
            _for_size: i32,
        ) -> (i32, i32, i32, i32) {
            let children = children(widget);
            let Some((more, tabs)) = children.split_last() else {
                return (0, 0, -1, -1);
            };
            if orientation == gtk::Orientation::Vertical {
                let high = children.iter().map(|child| child.measure(orientation, -1));
                let least = high.clone().map(|(min, ..)| min).max().unwrap_or(0);
                let natural = high.map(|(_, nat, ..)| nat).max().unwrap_or(0);
                return (least, natural, -1, -1);
            }
            let (least, whole) = tabs_width(&wants(tabs), front(tabs), natural(more));
            (least, whole, -1, -1)
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, _baseline: i32) {
            let children = children(widget);
            let Some((more, tabs)) = children.split_last() else {
                return;
            };
            let widths = fit_tabs(&wants(tabs), front(tabs), natural(more), width);
            let rtl = widget.direction() == gtk::TextDirection::Rtl;
            let from_start = |x: i32, wide: i32| if rtl { width - x - wide } else { x };
            let mut x = 0;
            for (tab, wide) in tabs.iter().zip(&widths) {
                tab.set_child_visible(wide.is_some());
                if let Some(wide) = *wide {
                    let at = from_start(x, wide);
                    tab.size_allocate(&gtk::Allocation::new(at, 0, wide, height), -1);
                    x += wide;
                }
            }
            let hidden = widths.contains(&None);
            more.set_child_visible(hidden);
            if hidden {
                let wide = natural(more);
                let at = from_start(width - wide, wide);
                more.size_allocate(&gtk::Allocation::new(at, 0, wide, height), -1);
            }
        }
    }

    fn wants(tabs: &[gtk::Widget]) -> Vec<Want> {
        tabs.iter()
            .map(|tab| {
                let (min, nat, ..) = tab.measure(gtk::Orientation::Horizontal, -1);
                Want {
                    least: nat.min(TAB_LEAST).max(min),
                    natural: nat.max(min),
                    given: None,
                }
            })
            .collect()
    }

    fn children(widget: &gtk::Widget) -> Vec<gtk::Widget> {
        std::iter::successors(widget.first_child(), gtk::Widget::next_sibling).collect()
    }

    fn front(tabs: &[gtk::Widget]) -> usize {
        tabs.iter()
            .position(|tab| {
                tab.downcast_ref::<gtk::ToggleButton>()
                    .is_some_and(gtk::ToggleButton::is_active)
            })
            .unwrap_or(0)
    }

    fn natural(widget: &gtk::Widget) -> i32 {
        let (min, nat, ..) = widget.measure(gtk::Orientation::Horizontal, -1);
        nat.max(min)
    }
}

glib::wrapper! {
    pub(crate) struct TabsLayout(ObjectSubclass<imp::TabsLayout>)
        @extends gtk::LayoutManager;
}

struct Tab {
    panel: Panel,
    name: String,
    button: gtk::ToggleButton,
}

pub(crate) struct Tabs {
    widget: gtk::Box,
    tabs: Vec<Tab>,
}

impl Tabs {
    pub(crate) fn new(panels: &[PanelEntry], front: Panel, more: &str) -> Rc<Self> {
        let layout: TabsLayout = glib::Object::new();
        let widget = gtk::Box::builder()
            .layout_manager(&layout)
            .css_classes([class::TABS])
            .accessible_role(gtk::AccessibleRole::TabList)
            .hexpand(true)
            .build();
        let mut tabs: Vec<Tab> = Vec::new();
        for entry in panels {
            let label = gtk::Label::builder()
                .label(entry.name.as_str())
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .build();
            let button = gtk::ToggleButton::builder()
                .child(&label)
                .css_classes(["flat"])
                .accessible_role(gtk::AccessibleRole::Tab)
                .tooltip_text(entry.name.as_str())
                .active(entry.panel == front)
                .focus_on_click(false)
                .build();
            button.update_property(&[gtk::accessible::Property::Label(entry.name.as_str())]);
            if let Some(first) = tabs.first() {
                button.set_group(Some(&first.button));
            }
            widget.append(&button);
            tabs.push(Tab {
                panel: entry.panel,
                name: entry.name.as_str().to_owned(),
                button,
            });
        }
        let this = Rc::new(Self { widget, tabs });
        this.widget.append(&this.drop_down(more));
        this
    }

    pub(crate) fn widget(&self) -> &gtk::Box {
        &self.widget
    }

    fn drop_down(self: &Rc<Self>, more: &str) -> gtk::MenuButton {
        let choose = gio::SimpleAction::new("choose", Some(glib::VariantTy::UINT32));
        let this = Rc::downgrade(self);
        choose.connect_activate(move |_, index| {
            let tab = index
                .and_then(glib::Variant::get::<u32>)
                .and_then(|index| usize::try_from(index).ok());
            if let (Some(this), Some(index)) = (this.upgrade(), tab)
                && let Some(tab) = this.tabs.get(index)
            {
                tab.button.set_active(true);
            }
        });
        let actions = gio::SimpleActionGroup::new();
        actions.add_action(&choose);
        self.widget.insert_action_group("tabs", Some(&actions));
        let button = gtk::MenuButton::builder()
            .icon_name(icon::named("chevron-down"))
            .css_classes(["flat"])
            .tooltip_text(more)
            .focus_on_click(false)
            .build();
        button.update_property(&[gtk::accessible::Property::Label(more)]);
        // Populated on open from whichever tabs are currently overflowed.
        let this = Rc::downgrade(self);
        button.set_create_popup_func(move |button| {
            let Some(this) = this.upgrade() else {
                return;
            };
            let menu = gio::Menu::new();
            for (index, tab) in (0u32..).zip(&this.tabs) {
                if !tab.button.is_child_visible() {
                    let item = gio::MenuItem::new(Some(&tab.name), None);
                    item.set_action_and_target_value(
                        Some("tabs.choose"),
                        Some(&index.to_variant()),
                    );
                    menu.append_item(&item);
                }
            }
            button.set_menu_model(Some(&menu));
        });
        button
    }

    pub(crate) fn connect_chosen(&self, chosen: impl Fn(Panel) + Clone + 'static) {
        for tab in &self.tabs {
            let (panel, chosen) = (tab.panel, chosen.clone());
            tab.button.connect_toggled(move |button| {
                if button.is_active() {
                    chosen(panel);
                }
            });
        }
    }

    pub(crate) fn show_front(&self, panel: Panel) {
        if let Some(tab) = self.tabs.iter().find(|tab| tab.panel == panel) {
            tab.button.set_active(true);
        }
        self.widget.queue_allocate();
    }

    pub(crate) fn holds(&self, panel: Panel) -> bool {
        self.tabs.iter().any(|tab| tab.panel == panel)
    }

    pub(crate) fn panel_at(&self, within: &gtk::Widget, x: f64, y: f64) -> Option<Panel> {
        let point = gtk::graphene::Point::new(narrow(x), narrow(y));
        self.tabs.iter().find_map(|tab| {
            let shown = tab.button.is_child_visible();
            let bounds = tab.button.compute_bounds(within)?;
            (shown && bounds.contains_point(&point)).then_some(tab.panel)
        })
    }

    /// Drop insertion edges before each visible tab and after the last (index = len), RTL-aware.
    pub(crate) fn gaps(&self) -> Vec<TabGap> {
        let rtl = self.widget.direction() == gtk::TextDirection::Rtl;
        let shown: Vec<(usize, gtk::graphene::Rect)> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, tab)| tab.button.is_child_visible())
            .filter_map(|(index, tab)| Some((index, tab.button.compute_bounds(&self.widget)?)))
            .collect();
        let edge = |bounds: &gtk::graphene::Rect, leading: bool| {
            let right = bounds.x() + bounds.width();
            f64::from(if leading == rtl { right } else { bounds.x() })
        };
        let mut gaps: Vec<TabGap> = shown
            .iter()
            .map(|(index, bounds)| TabGap {
                index: *index,
                x: edge(bounds, true),
            })
            .collect();
        if let Some((_, last)) = shown.last() {
            gaps.push(TabGap {
                index: self.tabs.len(),
                x: edge(last, false),
            });
        }
        gaps
    }
}
