// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A panel group's tabs: one flat toggle per panel, its name whole while
//! the group is wide enough, then cut short with an ellipsis down to a
//! least width; past that, the tabs that do not fit leave the row for a
//! drop-down at its end, which lists them. The tab in front always stays.
//! A small layout manager decides, as GTK's notebook hides tabs that do
//! not fit.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gio, glib};
use photolith::{Panel, PanelEntry};

use crate::icon;
use crate::style::class;

mod imp {
    use super::Cell;
    use adw::prelude::*;
    use adw::subclass::prelude::*;
    use gtk::glib;

    #[derive(Default)]
    pub(crate) struct TabsLayout {
        /// The least a tab is cut down to before it leaves the row.
        pub(super) least: Cell<i32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for TabsLayout {
        const NAME: &'static str = "PhotolithTabsLayout";
        type Type = super::TabsLayout;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for TabsLayout {}

    impl LayoutManagerImpl for TabsLayout {
        /// Across, at least the tab in front cut short, and the drop-down
        /// when there are others to list; at best every tab whole.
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
            let front = tabs.get(front(tabs)).map_or(0, |tab| self.floor(tab));
            let list = if tabs.len() > 1 { natural(more) } else { 0 };
            let least = front + list;
            let whole: i32 = tabs.iter().map(natural).sum();
            (least, whole.max(least), -1, -1)
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, _baseline: i32) {
            let children = children(widget);
            let Some((more, tabs)) = children.split_last() else {
                return;
            };
            let naturals: Vec<i32> = tabs.iter().map(natural).collect();
            let floors: Vec<i32> = tabs.iter().map(|tab| self.floor(tab)).collect();
            let (shown, room) = if floors.iter().sum::<i32>() <= width {
                (vec![true; tabs.len()], width)
            } else {
                // the tab in front first, then the others in order while
                // they fit beside the drop-down at their least
                let room = width - natural(more);
                let front = front(tabs);
                let mut used = floors.get(front).copied().unwrap_or(0);
                let mut shown = vec![false; tabs.len()];
                if let Some(slot) = shown.get_mut(front) {
                    *slot = true;
                }
                for (index, floor) in floors.iter().enumerate() {
                    if index == front {
                        continue;
                    }
                    if used + floor > room {
                        break;
                    }
                    shown[index] = true;
                    used += floor;
                }
                (shown, room)
            };
            let widths = share(&naturals, &floors, &shown, room);
            // in order from the start of the line, mirrored right to left
            let rtl = widget.direction() == gtk::TextDirection::Rtl;
            let from_start = |x: i32, wide: i32| if rtl { width - x - wide } else { x };
            let mut x = 0;
            for ((tab, show), wide) in tabs.iter().zip(&shown).zip(widths) {
                tab.set_child_visible(*show);
                if *show {
                    let at = from_start(x, wide);
                    tab.size_allocate(&gtk::Allocation::new(at, 0, wide, height), -1);
                    x += wide;
                }
            }
            let hidden = shown.contains(&false);
            more.set_child_visible(hidden);
            if hidden {
                let wide = natural(more);
                let at = from_start(width - wide, wide);
                more.size_allocate(&gtk::Allocation::new(at, 0, wide, height), -1);
            }
        }
    }

    impl TabsLayout {
        /// The least `tab` is cut down to: the least width, unless its
        /// name is shorter, and never under what it can be drawn in.
        fn floor(&self, tab: &gtk::Widget) -> i32 {
            let (min, nat, ..) = tab.measure(gtk::Orientation::Horizontal, -1);
            nat.min(self.least.get()).max(min)
        }
    }

    fn children(widget: &gtk::Widget) -> Vec<gtk::Widget> {
        std::iter::successors(widget.first_child(), gtk::Widget::next_sibling).collect()
    }

    /// The tab in front: the one toggled on.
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

    /// The widths of the shown tabs in `room`: each its floor, and what is
    /// left shared out toward their whole widths, in proportion to what
    /// each lacks. Hidden tabs get nothing.
    pub(super) fn share(naturals: &[i32], floors: &[i32], shown: &[bool], room: i32) -> Vec<i32> {
        let visible = || {
            shown
                .iter()
                .zip(naturals.iter().zip(floors))
                .filter(|(show, _)| **show)
        };
        let base: i32 = visible().map(|(_, (_, floor))| floor).sum();
        let lack: i32 = visible().map(|(_, (natural, floor))| natural - floor).sum();
        let spare = (room - base).clamp(0, lack);
        naturals
            .iter()
            .zip(floors)
            .zip(shown)
            .map(|((natural, floor), show)| {
                if !show {
                    return 0;
                }
                let more = if lack > 0 {
                    i32::try_from(i64::from(natural - floor) * i64::from(spare) / i64::from(lack))
                        .unwrap_or(0)
                } else {
                    0
                };
                floor + more
            })
            .collect()
    }
}

glib::wrapper! {
    /// Lays out a group's tabs and its drop-down.
    pub(crate) struct TabsLayout(ObjectSubclass<imp::TabsLayout>)
        @extends gtk::LayoutManager;
}

/// One tab.
struct Tab {
    panel: Panel,
    name: String,
    button: gtk::ToggleButton,
}

/// A group's tabs.
pub(crate) struct Tabs {
    widget: gtk::Box,
    tabs: Vec<Tab>,
}

impl Tabs {
    /// Tabs for `panels`, `front` toggled on, cut down to `least` pixels
    /// before they leave the row for the drop-down named `more`.
    pub(crate) fn new(panels: &[PanelEntry], front: Panel, least: i32, more: &str) -> Rc<Self> {
        let layout: TabsLayout = glib::Object::new();
        layout.imp().least.set(least);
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

    /// The drop-down listing the tabs that left the row; choosing one
    /// brings it to the front, and into the row.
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
            .build();
        button.update_property(&[gtk::accessible::Property::Label(more)]);
        // made as it opens, from the tabs not in the row just then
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

    /// Calls `chosen` with the panel whose tab the user brings to the
    /// front.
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

    /// Shows `panel` in front, its tab in the row.
    pub(crate) fn show_front(&self, panel: Panel) {
        if let Some(tab) = self.tabs.iter().find(|tab| tab.panel == panel) {
            tab.button.set_active(true);
        }
        self.widget.queue_allocate();
    }

    /// Whether `panel` has a tab here.
    pub(crate) fn holds(&self, panel: Panel) -> bool {
        self.tabs.iter().any(|tab| tab.panel == panel)
    }

    /// The panel whose tab is at `x`, `y` in `within`.
    pub(crate) fn panel_at(&self, within: &gtk::Widget, x: f64, y: f64) -> Option<Panel> {
        let point = gtk::graphene::Point::new(narrow(x), narrow(y));
        self.tabs.iter().find_map(|tab| {
            let shown = tab.button.is_child_visible();
            let bounds = tab.button.compute_bounds(within)?;
            (shown && bounds.contains_point(&point)).then_some(tab.panel)
        })
    }

    /// Where across the row the line stands for a tab dropped at `index`:
    /// before the tab at `index` if it shows, else after the last that
    /// does; mirrored right to left.
    pub(crate) fn slot(&self, index: usize) -> Option<f64> {
        let rtl = self.widget.direction() == gtk::TextDirection::Rtl;
        let bounds = |tab: &Tab| {
            let shown = tab.button.is_child_visible();
            shown
                .then(|| tab.button.compute_bounds(&self.widget))
                .flatten()
        };
        let edge = |bounds: gtk::graphene::Rect, leading: bool| {
            let right = bounds.x() + bounds.width();
            f64::from(if leading == rtl { right } else { bounds.x() })
        };
        if let Some(next) = self.tabs.iter().skip(index).find_map(bounds) {
            return Some(edge(next, true));
        }
        self.tabs
            .iter()
            .rev()
            .find_map(bounds)
            .map(|last| edge(last, false))
    }

    /// Where a tab dropped at `x` in the row goes: before the first shown
    /// tab whose middle is past it.
    pub(crate) fn index_at(&self, x: f64) -> usize {
        let rtl = self.widget.direction() == gtk::TextDirection::Rtl;
        self.tabs
            .iter()
            .take_while(|tab| {
                !tab.button.is_child_visible()
                    || tab
                        .button
                        .compute_bounds(&self.widget)
                        .is_some_and(|bounds| {
                            let middle = f64::from(bounds.x() + bounds.width() / 2.0);
                            if rtl { middle > x } else { middle < x }
                        })
            })
            .count()
    }
}

/// A pointer position as GSK takes it.
#[expect(
    clippy::cast_possible_truncation,
    reason = "pointer positions are far inside f32's range"
)]
fn narrow(position: f64) -> f32 {
    position as f32
}

#[cfg(test)]
mod tests {
    use super::imp::share;

    #[test]
    fn shown_tabs_share_what_is_left_toward_their_whole_widths() {
        // room for the floors and half of what they lack
        let widths = share(&[100, 60, 80], &[60, 60, 60], &[true, true, true], 210);
        assert_eq!(widths, [80, 60, 70]);
        // a hidden tab gets nothing; the others reach their whole widths
        let widths = share(&[100, 60, 80], &[60, 60, 60], &[true, false, true], 500);
        assert_eq!(widths, [100, 0, 80]);
        // too little room: the floors, no less
        let widths = share(&[100, 60], &[60, 60], &[true, true], 50);
        assert_eq!(widths, [60, 60]);
    }
}
