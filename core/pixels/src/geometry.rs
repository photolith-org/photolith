// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Integer points and rectangles, each tagged with the coordinate space it
//! belongs to so that values from different spaces cannot be mixed.

use std::fmt::Debug;
use std::hash::Hash;
use std::marker::PhantomData;

/// A coordinate space. Implemented by marker types that are never constructed.
pub trait Space: Copy + Eq + Hash + Debug + 'static {}

/// Document coordinates, in whole pixels of the canvas: the origin is the
/// canvas's top-left corner, x grows to the right and y grows downward.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Canvas {}

impl Space for Canvas {}

/// The position of one pixel in the space `S`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Point<S: Space> {
    /// Horizontal position, growing to the right.
    pub x: i32,
    /// Vertical position, growing downward.
    pub y: i32,
    space: PhantomData<S>,
}

impl<S: Space> Point<S> {
    /// The pixel at `x`, `y`.
    #[must_use]
    pub const fn new(x: i32, y: i32) -> Self {
        Self {
            x,
            y,
            space: PhantomData,
        }
    }
}

/// A rectangle of whole pixels in the space `S`. The left and top edges are
/// inside, the right and bottom edges are outside, so `width` is
/// `right - left`. A rectangle may be empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rect<S: Space> {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    space: PhantomData<S>,
}

impl<S: Space> Rect<S> {
    /// The rectangle between the given edges. An edge pair given in the wrong
    /// order yields an empty rectangle at `left`, `top`.
    #[must_use]
    pub fn from_edges(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right: right.max(left),
            bottom: bottom.max(top),
            space: PhantomData,
        }
    }

    /// The rectangle of `width` by `height` pixels whose top-left pixel is
    /// `origin`, or `None` when its far edges lie beyond the coordinate range.
    #[must_use]
    pub fn from_size(origin: Point<S>, width: u32, height: u32) -> Option<Self> {
        let right = origin.x.checked_add_unsigned(width)?;
        let bottom = origin.y.checked_add_unsigned(height)?;
        Some(Self::from_edges(origin.x, origin.y, right, bottom))
    }

    /// The same rectangle declared to lie in the space `T`. An explicit
    /// conversion for the places where two spaces coincide; it changes no
    /// coordinate.
    #[must_use]
    pub const fn retag<T: Space>(self) -> Rect<T> {
        Rect {
            left: self.left,
            top: self.top,
            right: self.right,
            bottom: self.bottom,
            space: PhantomData,
        }
    }

    /// The first column inside the rectangle.
    #[must_use]
    pub const fn left(&self) -> i32 {
        self.left
    }

    /// The first row inside the rectangle.
    #[must_use]
    pub const fn top(&self) -> i32 {
        self.top
    }

    /// The first column past the rectangle.
    #[must_use]
    pub const fn right(&self) -> i32 {
        self.right
    }

    /// The first row past the rectangle.
    #[must_use]
    pub const fn bottom(&self) -> i32 {
        self.bottom
    }

    /// The top-left pixel.
    #[must_use]
    pub const fn origin(&self) -> Point<S> {
        Point::new(self.left, self.top)
    }

    /// The number of columns.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.right.abs_diff(self.left)
    }

    /// The number of rows.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.bottom.abs_diff(self.top)
    }

    /// The number of pixels. A count of pixels can exceed the address space
    /// of a 32-bit target, so it is never a `usize`.
    #[must_use]
    pub fn area(&self) -> u64 {
        u64::from(self.width()) * u64::from(self.height())
    }

    /// Whether the rectangle holds no pixel.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.left == self.right || self.top == self.bottom
    }

    /// Whether `point` lies inside.
    #[must_use]
    pub const fn contains(&self, point: Point<S>) -> bool {
        self.left <= point.x && point.x < self.right && self.top <= point.y && point.y < self.bottom
    }

    /// The pixels that lie in both rectangles; empty when they do not overlap.
    #[must_use]
    pub fn intersection(&self, other: &Self) -> Self {
        Self::from_edges(
            self.left.max(other.left),
            self.top.max(other.top),
            self.right.min(other.right),
            self.bottom.min(other.bottom),
        )
    }

    /// The smallest rectangle that holds every pixel of both. An empty
    /// rectangle contributes nothing, wherever it is.
    #[must_use]
    pub fn union(&self, other: &Self) -> Self {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        Self::from_edges(
            self.left.min(other.left),
            self.top.min(other.top),
            self.right.max(other.right),
            self.bottom.max(other.bottom),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Canvas, Point, Rect};

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect<Canvas> {
        Rect::from_edges(left, top, right, bottom)
    }

    #[test]
    fn edges_are_half_open() {
        let r = rect(-2, 3, 5, 4);
        assert_eq!((r.width(), r.height(), r.area()), (7, 1, 7));
        assert!(r.contains(Point::new(-2, 3)));
        assert!(r.contains(Point::new(4, 3)));
        assert!(!r.contains(Point::new(5, 3)));
        assert!(!r.contains(Point::new(0, 4)));
    }

    #[test]
    fn edges_in_the_wrong_order_give_an_empty_rectangle() {
        let r = rect(10, 10, 4, 20);
        assert!(r.is_empty());
        assert_eq!((r.left(), r.right(), r.area()), (10, 10, 0));
    }

    #[test]
    fn the_widest_rectangle_has_a_width_that_fits() {
        let r = rect(i32::MIN, i32::MIN, i32::MAX, i32::MAX);
        assert_eq!(r.width(), u32::MAX);
        assert_eq!(r.area(), u64::from(u32::MAX) * u64::from(u32::MAX));
    }

    #[test]
    fn a_size_that_leaves_the_coordinate_range_is_refused() {
        assert_eq!(
            Rect::from_size(Point::<Canvas>::new(-3, 7), 10, 2),
            Some(rect(-3, 7, 7, 9))
        );
        assert_eq!(
            Rect::from_size(Point::<Canvas>::new(i32::MAX - 1, 0), 2, 1),
            None
        );
        assert_eq!(
            Rect::from_size(Point::<Canvas>::new(0, 1), 1, u32::MAX),
            None
        );
    }

    #[test]
    fn intersection_of_overlapping_and_of_separate_rectangles() {
        assert_eq!(
            rect(0, 0, 10, 10).intersection(&rect(6, -4, 20, 3)),
            rect(6, 0, 10, 3)
        );
        assert!(
            rect(0, 0, 10, 10)
                .intersection(&rect(10, 0, 20, 10))
                .is_empty()
        );
        assert!(
            rect(0, 0, 10, 10)
                .intersection(&rect(30, 30, 40, 40))
                .is_empty()
        );
    }

    #[test]
    fn union_ignores_an_empty_rectangle() {
        let a = rect(0, 0, 4, 4);
        assert_eq!(a.union(&rect(-2, 6, 1, 9)), rect(-2, 0, 4, 9));
        assert_eq!(a.union(&rect(100, 100, 100, 200)), a);
        assert_eq!(rect(100, 100, 100, 200).union(&a), a);
    }
}
