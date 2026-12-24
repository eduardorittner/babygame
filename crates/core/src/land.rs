//! The land: the planet is cut into five areas, rings around the north
//! pole like bands of latitude, and she can only walk where it is open.
//! The first area (her house and the boutique) is open from the start;
//! each next one opens after `STARS_PER_SECTION` more stars of finished
//! quests, about five medium (two-star) ones.
//!
//! - Area 1: her house and the boutique.
//! - Area 2: the pet shop, and a mountain with a bunny on top: walking up
//!   to it makes it hers.
//! - Area 3: the accessory shop, and a garden where she plants flowers
//!   with a hoe.
//! - Area 4: the garage, and a dirt track that times her laps.
//! - Area 5: the hangar, which sells planes, and a runway across the
//!   south pole to take off from.
//!
//! Places are given as a distance from the north pole along the surface
//! and a direction around it, turned into unit vectors with an integer
//! sine and cosine, so they are the same on every target.

use crate::constants::*;
use crate::fixed::{normalize_wide, Vec3};
use crate::gear;
use crate::math::isqrt_u64;
use crate::village;
use crate::world::surface_chord_mu;

/// pi in `ONE` = 1 radian.
pub const PI: i64 = 52_707_179;

/// sin and cos of `angle` (`ONE` = 1 radian, at most a full turn either
/// way), from their Taylor series in integers: within a few units of
/// `ONE` of the true values.
pub const fn sin_cos(angle: i64) -> (i64, i64) {
    assert!(angle.abs() <= 2 * PI + 1);
    let one = ONE as i64;
    let square = angle * angle / one;
    let (mut sin, mut cos) = (0, 0);
    let (mut term_sin, mut term_cos) = (angle, one);
    let mut k = 1;
    // 2 pi to the 30th over 30 factorial is below one unit.
    while k <= 15 {
        sin += term_sin;
        cos += term_cos;
        term_sin = -term_sin * square / one / ((2 * k) * (2 * k + 1));
        term_cos = -term_cos * square / one / ((2 * k - 1) * (2 * k));
        k += 1;
    }
    (sin, cos)
}

/// A quarter turn around the pole, counted from +x toward +z.
pub const fn quarter_turns(quarters: i64) -> i64 {
    quarters * PI / 2
}

/// The surface point `distance_mu` from the north pole (along the
/// surface), in the direction `azimuth` (`ONE` = 1 radian) around it: at
/// angle a from the pole, (sin a cos t, cos a, sin a sin t).
pub fn surface_point(distance_mu: i32, azimuth: i64) -> Vec3 {
    let one = i64::from(ONE);
    let (sin_a, cos_a) = sin_cos(gear::surface_angle(distance_mu));
    let (sin_t, cos_t) = sin_cos(azimuth);
    normalize_wide(sin_a * cos_t / one, cos_a, sin_a * sin_t / one)
}

/// Where area `n + 1` ends and area `n + 2` starts, as the height (y) of
/// the border: the cosine of `n + 1` fifths of a half turn.
pub const SECTION_FLOOR_Y: [i32; SECTIONS_COUNT - 1] = section_floors();

const fn section_floors() -> [i32; SECTIONS_COUNT - 1] {
    let mut floors = [0; SECTIONS_COUNT - 1];
    let mut index = 0;
    while index < SECTIONS_COUNT - 1 {
        let angle = (index as i64 + 1) * PI / SECTIONS_COUNT as i64;
        floors[index] = sin_cos(angle).1 as i32;
        index += 1;
    }
    floors
}

/// How far along the surface each border is from the north pole.
pub const fn border_distance_mu(border: usize) -> i32 {
    assert!(border >= 1 && border < SECTIONS_COUNT);
    // pi * R * border / 5, with pi as 355 / 113.
    (355 * PLANET_RADIUS_MU as i64 * border as i64 / 113 / SECTIONS_COUNT as i64) as i32
}

/// How many areas are open after this many stars of finished quests.
pub fn sections_unlocked(stars_earned: u32) -> u8 {
    let open = 1 + stars_earned / STARS_PER_SECTION;
    open.min(SECTIONS_COUNT as u32) as u8
}

/// Stars still missing until the next area opens, if one is closed.
pub fn stars_to_next_section(stars_earned: u32) -> Option<u32> {
    if usize::from(sections_unlocked(stars_earned)) >= SECTIONS_COUNT {
        return None;
    }
    Some(STARS_PER_SECTION - stars_earned % STARS_PER_SECTION)
}

/// The area (1 ..= `SECTIONS_COUNT`) a point is in.
pub fn section_of(position: Vec3) -> u8 {
    let past = SECTION_FLOOR_Y
        .iter()
        .filter(|&&floor| position.y < floor)
        .count();
    1 + past as u8
}

/// Whether she may stand at `position` with `unlocked` areas open.
pub fn is_open(position: Vec3, unlocked: u8) -> bool {
    assert!((1..=SECTIONS_COUNT as u8).contains(&unlocked));
    section_of(position) <= unlocked
}

/// Moves a point back to the edge of the open land if it is past it:
/// straight back toward the north pole, to just inside the border.
pub fn confine_to_sections(position: Vec3, unlocked: u8) -> Vec3 {
    if is_open(position, unlocked) {
        return position;
    }
    let one = i64::from(ONE);
    let y = i64::from(SECTION_FLOOR_Y[usize::from(unlocked) - 1]) + BORDER_MARGIN;
    let across = isqrt_u64((one * one - y * y) as u64) as i64;
    let (x, z) = (i64::from(position.x), i64::from(position.z));
    let length = isqrt_u64((x * x + z * z) as u64) as i64;
    // Right under the south pole there is no "back": any way will do.
    let (x, z) = if length < BORDER_MARGIN {
        (across, 0)
    } else {
        (x * across / length, z * across / length)
    };
    let confined = normalize_wide(x, y, z);
    assert!(is_open(confined, unlocked));
    confined
}

/// How far inside the border a point outside is put back, in `ONE`
/// units of height: a few millimeters, more than any rounding.
const BORDER_MARGIN: i64 = 256;

/// True when she stands at the border of the open land (so the shell can
/// say why she can't go on).
pub fn at_border(position: Vec3, unlocked: u8) -> bool {
    let Some(&floor) = SECTION_FLOOR_Y.get(usize::from(unlocked) - 1) else {
        return false;
    };
    let distance = i64::from(position.y) - i64::from(floor);
    (0..BORDER_NEAR).contains(&distance)
}

/// About 40 cm in height near the borders.
const BORDER_NEAR: i64 = 100_000;

/// Where anything that moves may be: in the open land and out of the
/// houses.
pub fn confine(position: Vec3, unlocked: u8) -> Vec3 {
    village::push_out_of_houses(confine_to_sections(position, unlocked))
}

/// North along the surface at a place (not a pole): the way to the north
/// pole. Worked out in full precision, unlike `Vec3::UP.tangent_to`, which
/// loses too much near the south pole, where north is nearly straight up.
pub fn north_at(position: Vec3) -> Vec3 {
    assert!(position.is_unit());
    // In the first four areas the simple way is precise enough, and the
    // village was laid out with it: keep it there, to the last bit.
    if section_of(position) < SECTIONS_COUNT as u8 {
        return Vec3::UP.tangent_to(position);
    }
    let one = i64::from(ONE);
    let (x, y, z) = (
        i64::from(position.x),
        i64::from(position.y),
        i64::from(position.z),
    );
    // UP - position * (position . UP), in ONE^2 / 2^19 units (within
    // `normalize_wide`'s range).
    let scale = 1 << 19;
    let north = normalize_wide(-x * y / scale, (one * one - y * y) / scale, -z * y / scale);
    assert!(north.is_orthogonal_to(position));
    north
}

/// North and east along the surface at a place (not a pole): the axes
/// for laying out the garden and the track.
pub fn local_axes(center: Vec3) -> (Vec3, Vec3) {
    let north = north_at(center);
    let east = north.cross(center).normalize();
    (north, east)
}

/// The point `north_mu` and `east_mu` away from `center`, for short
/// distances (a few meters).
pub fn offset(center: Vec3, north_mu: i32, east_mu: i32) -> Vec3 {
    let (north, east) = local_axes(center);
    let one = i64::from(ONE);
    let n = gear::surface_angle(north_mu);
    let e = gear::surface_angle(east_mu);
    normalize_wide(
        i64::from(center.x) + (i64::from(north.x) * n + i64::from(east.x) * e) / one,
        i64::from(center.y) + (i64::from(north.y) * n + i64::from(east.y) * e) / one,
        i64::from(center.z) + (i64::from(north.z) * n + i64::from(east.z) * e) / one,
    )
}

// ---------------------------------------------------------------- mountain

/// The top of the mountain in area 2, where the bunny waits.
pub fn mountain_summit() -> Vec3 {
    surface_point(MOUNTAIN_DISTANCE_MU, quarter_turns(1))
}

/// How high the ground is at `position`: a smooth round hill, highest at
/// the summit. Only the shell uses the height (she walks on the hill
/// without slowing down), but its shape is part of the land.
pub fn ground_mu(position: Vec3) -> i32 {
    let distance = surface_chord_mu(position, mountain_summit());
    let radius = i64::from(MOUNTAIN_RADIUS_MU);
    if distance >= radius {
        return 0;
    }
    let height = i64::from(MOUNTAIN_HEIGHT_MU);
    (height - height * distance * distance / (radius * radius)) as i32
}

// ------------------------------------------------------------------ garden

pub fn garden_center() -> Vec3 {
    surface_point(GARDEN_DISTANCE_MU, quarter_turns(3))
}

/// The middle of a garden plot: two rows of three.
pub fn garden_plot(plot: usize) -> Vec3 {
    assert!(plot < GARDEN_PLOTS);
    let columns = GARDEN_PLOTS / 2;
    let column = (plot % columns) as i32 - 1;
    let row = (plot / columns) as i32;
    let spacing = GARDEN_PLOT_SPACING_MU;
    offset(
        garden_center(),
        (2 * row - 1) * spacing / 2,
        column * spacing,
    )
}

/// The plot she stands on, if any.
pub fn plot_near(position: Vec3) -> Option<usize> {
    (0..GARDEN_PLOTS).find(|&plot| {
        surface_chord_mu(position, garden_plot(plot)) <= i64::from(GARDEN_PLOT_RANGE_MU)
    })
}

/// A flower in a plot: which of `FLOWER_KINDS`, and when it was planted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Planted {
    pub flower: u8,
    pub planted_tick: u64,
}

impl Planted {
    /// 0 a sprout, 1 a bud, 2 in bloom.
    pub fn stage(self, tick: u64) -> u8 {
        assert!(tick >= self.planted_tick);
        let grown = (tick - self.planted_tick) / FLOWER_STAGE_TICKS;
        grown.min(2) as u8
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Garden {
    pub plots: [Option<Planted>; GARDEN_PLOTS],
    /// Lifetime count; the next flower is kind `flowers_planted %
    /// FLOWER_KINDS`, so the garden comes out in every color.
    pub flowers_planted: u32,
}

impl Garden {
    pub fn new() -> Garden {
        Garden {
            plots: [None; GARDEN_PLOTS],
            flowers_planted: 0,
        }
    }

    pub fn check(&self, tick: u64) -> Result<(), &'static str> {
        for planted in self.plots.iter().flatten() {
            if planted.flower >= FLOWER_KINDS {
                return Err("a flower that does not exist is planted");
            }
            if planted.planted_tick > tick {
                return Err("a flower was planted in the future");
            }
        }
        Ok(())
    }
}

impl Default for Garden {
    fn default() -> Garden {
        Garden::new()
    }
}

// ------------------------------------------------------------------- track

pub fn track_center() -> Vec3 {
    surface_point(TRACK_DISTANCE_MU, quarter_turns(0))
}

/// Whether `position` is on the dirt of the track (a ring).
pub fn on_track(position: Vec3) -> bool {
    let distance = surface_chord_mu(position, track_center());
    (i64::from(TRACK_RADIUS_INNER_MU)..=i64::from(TRACK_RADIUS_OUTER_MU)).contains(&distance)
}

/// Which quarter of the ring a point is in, 0 ..= 3, counterclockwise
/// seen from above, starting north-east.
fn track_quadrant(position: Vec3) -> u8 {
    let (north, east) = local_axes(track_center());
    match (position.dot(east) >= 0, position.dot(north) >= 0) {
        (true, true) => 0,
        (false, true) => 1,
        (false, false) => 2,
        (true, false) => 3,
    }
}

/// A lap in progress: the quarter she is in and how many quarters she
/// has crossed into, all one way round (`direction` +1 or -1, 0 before
/// the first crossing, which starts the clock).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lap {
    pub quadrant: u8,
    pub direction: i8,
    pub quarters: u8,
    pub start_tick: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Track {
    pub laps: u32,
    /// The fastest lap so far, 0 before the first.
    pub best_lap_ticks: u32,
    /// Only while she rides on the track.
    pub lap: Option<Lap>,
}

impl Track {
    /// Follows her around the ring for one tick. Returns the time of a
    /// lap she just finished. Leaving the dirt, getting off, or turning
    /// back starts over.
    pub fn update(&mut self, position: Vec3, riding: bool, tick: u64) -> Option<u32> {
        if !riding || !on_track(position) {
            self.lap = None;
            return None;
        }
        let quadrant = track_quadrant(position);
        let fresh = Lap {
            quadrant,
            direction: 0,
            quarters: 0,
            start_tick: 0,
        };
        let Some(mut lap) = self.lap else {
            self.lap = Some(fresh);
            return None;
        };
        if quadrant == lap.quadrant {
            return None;
        }
        let step: i8 = if quadrant == (lap.quadrant + 1) % 4 {
            1
        } else if quadrant == (lap.quadrant + 3) % 4 {
            -1
        } else {
            // Across the middle: not a lap.
            self.lap = Some(fresh);
            return None;
        };
        let mut finished = None;
        lap.quadrant = quadrant;
        if lap.direction != step {
            // The first crossing (or a turn back) starts the clock.
            lap.direction = step;
            lap.quarters = 0;
            lap.start_tick = tick;
        } else {
            lap.quarters += 1;
            if lap.quarters == 4 {
                let ticks = u32::try_from(tick - lap.start_tick).unwrap_or(u32::MAX);
                self.laps = self.laps.saturating_add(1);
                if self.best_lap_ticks == 0 || ticks < self.best_lap_ticks {
                    self.best_lap_ticks = ticks;
                }
                lap.quarters = 0;
                lap.start_tick = tick;
                finished = Some(ticks);
            }
        }
        self.lap = Some(lap);
        finished
    }

    pub fn check(&self, tick: u64, riding: bool) -> Result<(), &'static str> {
        let Some(lap) = self.lap else {
            return Ok(());
        };
        if !riding {
            return Err("a lap on foot");
        }
        if lap.quadrant >= 4 || lap.quarters >= 4 || !(-1..=1).contains(&lap.direction) {
            return Err("a lap out of range");
        }
        if lap.direction == 0 && (lap.quarters != 0 || lap.start_tick != 0) {
            return Err("a lap that has not started is counting");
        }
        if lap.start_tick > tick {
            return Err("a lap started in the future");
        }
        Ok(())
    }
}

// ------------------------------------------------------------------ runway

/// The south pole, the middle of the runway.
pub const SOUTH_POLE: Vec3 = Vec3 {
    x: 0,
    y: -ONE,
    z: 0,
};

/// Whether `position` is on the runway: a straight strip through the
/// south pole along the x axis (the great circle in the x-y plane),
/// `RUNWAY_HALF_LENGTH_MU` to each side of the pole.
pub fn on_runway(position: Vec3) -> bool {
    let radius = i64::from(PLANET_RADIUS_MU);
    let one = i64::from(ONE);
    // Distance from the runway's middle line, nearly: R sin(angle).
    let off_line = i64::from(position.z).abs() * radius / one;
    off_line <= i64::from(RUNWAY_HALF_WIDTH_MU)
        && surface_chord_mu(position, SOUTH_POLE) <= i64::from(RUNWAY_HALF_LENGTH_MU)
}

/// A point on the runway's middle line, `along_mu` from the pole toward
/// +x (negative: toward -x).
pub fn runway_point(along_mu: i32) -> Vec3 {
    let (sin, cos) = sin_cos(gear::surface_angle(along_mu));
    normalize_wide(sin, -cos, 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::village::HOUSE_IDS;

    #[test]
    fn sine_and_cosine_are_close() {
        let one = i64::from(ONE);
        // (angle, sin, cos) at 0, pi/6, pi/2, pi, 3 pi / 2, 2 pi.
        let cases = [
            (0, 0, one),
            (PI / 6, one / 2, 14_529_495),
            (PI / 2, one, 0),
            (PI, 0, -one),
            (3 * PI / 2, -one, 0),
            (2 * PI, 0, one),
        ];
        for (angle, sin, cos) in cases {
            let (s, c) = sin_cos(angle);
            assert!((s - sin).abs() <= 16, "sin({angle}) = {s}, not {sin}");
            assert!((c - cos).abs() <= 16, "cos({angle}) = {c}, not {cos}");
        }
    }

    #[test]
    fn places_are_where_they_say() {
        for distance in [0, 14_000, 36_000, 60_000, 84_000, 119_000] {
            for quarters in 0..4 {
                let point = surface_point(distance, quarter_turns(quarters));
                assert!(point.is_unit());
                let from_pole = surface_chord_mu(point, Vec3::UP);
                // The chord is a little shorter than the arc.
                let angle = gear::surface_angle(distance);
                let chord = 2 * sin_cos(angle / 2).0 * i64::from(PLANET_RADIUS_MU) / i64::from(ONE);
                assert!((from_pole - chord).abs() <= 2, "{distance} {quarters}");
            }
        }
    }

    #[test]
    fn five_areas_open_one_by_one() {
        assert_eq!(sections_unlocked(0), 1);
        assert_eq!(sections_unlocked(STARS_PER_SECTION - 1), 1);
        assert_eq!(sections_unlocked(STARS_PER_SECTION), 2);
        assert_eq!(sections_unlocked(4 * STARS_PER_SECTION), 5);
        assert_eq!(sections_unlocked(u32::MAX), 5);
        assert_eq!(stars_to_next_section(3), Some(STARS_PER_SECTION - 3));
        assert_eq!(stars_to_next_section(4 * STARS_PER_SECTION), None);
        assert_eq!(section_of(Vec3::UP), 1);
        let south = Vec3 {
            x: 0,
            y: -ONE,
            z: 0,
        };
        assert_eq!(section_of(south), 5);
        for border in 1..SECTIONS_COUNT {
            let distance = border_distance_mu(border);
            let before = surface_point(distance - 50, quarter_turns(1));
            let after = surface_point(distance + 50, quarter_turns(1));
            assert_eq!(usize::from(section_of(before)), border);
            assert_eq!(usize::from(section_of(after)), border + 1);
        }
    }

    #[test]
    fn closed_land_pushes_back_to_the_border() {
        let south = Vec3 {
            x: 0,
            y: -ONE,
            z: 0,
        };
        for unlocked in 1..SECTIONS_COUNT as u8 {
            for point in [south, surface_point(100_000, quarter_turns(3))] {
                let confined = confine_to_sections(point, unlocked);
                assert!(confined.is_unit());
                assert_eq!(section_of(confined), unlocked);
                assert!(at_border(confined, unlocked));
            }
        }
        let open = surface_point(5_000, 0);
        assert_eq!(confine_to_sections(open, 1), open);
        assert!(!at_border(open, 1));
        assert!(!at_border(south, 5));
    }

    #[test]
    fn every_place_is_in_its_area_and_clear_of_the_borders() {
        let one_area = |center: Vec3, radius_mu: i32, area: u8| {
            for (north, east) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let edge = offset(center, north * radius_mu, east * radius_mu);
                assert_eq!(
                    section_of(edge),
                    area,
                    "{center:?} reaches out of area {area}"
                );
            }
        };
        let houses = [1, 1, 4, 2, 3, 5];
        for (house, area) in HOUSE_IDS.into_iter().zip(houses) {
            assert_eq!(house.section(), area);
            one_area(house.center(), HOUSE_RADIUS_MU + 1_000, area);
            one_area(house.door(), DOOR_RANGE_MU, area);
        }
        one_area(mountain_summit(), MOUNTAIN_RADIUS_MU, 2);
        one_area(garden_center(), 2 * GARDEN_PLOT_SPACING_MU, 3);
        one_area(track_center(), TRACK_RADIUS_OUTER_MU + 500, 4);
        for along in [
            -RUNWAY_HALF_LENGTH_MU - 1_000,
            RUNWAY_HALF_LENGTH_MU + 1_000,
        ] {
            assert_eq!(section_of(runway_point(along)), 5);
        }
        // And nothing overlaps: houses, hill, garden and track.
        let places = [
            (mountain_summit(), MOUNTAIN_RADIUS_MU),
            (garden_center(), 2 * GARDEN_PLOT_SPACING_MU),
            (track_center(), TRACK_RADIUS_OUTER_MU),
        ];
        for (place, radius) in places {
            for house in HOUSE_IDS {
                let apart = surface_chord_mu(place, house.center());
                assert!(apart > i64::from(radius + HOUSE_RADIUS_MU + 1_000));
            }
        }
        // The runway runs clear of the hangar, door included.
        for along in (-RUNWAY_HALF_LENGTH_MU..=RUNWAY_HALF_LENGTH_MU).step_by(500) {
            let point = runway_point(along);
            for house in HOUSE_IDS {
                let apart = surface_chord_mu(point, house.center());
                assert!(apart > i64::from(RUNWAY_HALF_WIDTH_MU + HOUSE_RADIUS_MU + 1_000));
            }
        }
    }

    #[test]
    fn the_runway_is_a_strip_across_the_south_pole() {
        assert!(on_runway(SOUTH_POLE));
        for along in [
            -RUNWAY_HALF_LENGTH_MU + 100,
            -7_000,
            0,
            7_000,
            RUNWAY_HALF_LENGTH_MU - 100,
        ] {
            let point = runway_point(along);
            assert!(point.is_unit());
            assert!(on_runway(point), "{along}");
            // Across the runway is along z.
            let east = Vec3 { x: 0, y: 0, z: ONE };
            assert!(on_runway(offset_from(
                point,
                east,
                RUNWAY_HALF_WIDTH_MU - 200
            )));
            assert!(!on_runway(offset_from(
                point,
                east,
                RUNWAY_HALF_WIDTH_MU + 200
            )));
        }
        assert!(!on_runway(runway_point(RUNWAY_HALF_LENGTH_MU + 300)));
        assert!(!on_runway(runway_point(-RUNWAY_HALF_LENGTH_MU - 300)));
        assert!(!on_runway(Vec3::UP));
    }

    /// `distance_mu` from `point` along the unit direction `toward` (for
    /// short distances).
    fn offset_from(point: Vec3, toward: Vec3, distance_mu: i32) -> Vec3 {
        gear::step_along(point, toward.tangent_to(point), distance_mu)
    }

    #[test]
    fn the_hill_is_highest_on_top() {
        assert_eq!(ground_mu(mountain_summit()), MOUNTAIN_HEIGHT_MU);
        let side = offset(mountain_summit(), MOUNTAIN_RADIUS_MU / 2, 0);
        let height = ground_mu(side);
        assert!(height > 0 && height < MOUNTAIN_HEIGHT_MU);
        assert_eq!(ground_mu(Vec3::UP), 0);
    }

    #[test]
    fn plots_are_apart_and_found_underfoot() {
        for plot in 0..GARDEN_PLOTS {
            assert_eq!(plot_near(garden_plot(plot)), Some(plot));
            for other in plot + 1..GARDEN_PLOTS {
                let apart = surface_chord_mu(garden_plot(plot), garden_plot(other));
                assert!(apart > 2 * i64::from(GARDEN_PLOT_RANGE_MU));
            }
        }
        assert_eq!(plot_near(garden_center()), None);
        let planted = Planted {
            flower: 0,
            planted_tick: 10,
        };
        assert_eq!(planted.stage(10), 0);
        assert_eq!(planted.stage(10 + FLOWER_STAGE_TICKS), 1);
        assert_eq!(planted.stage(10 + 9 * FLOWER_STAGE_TICKS), 2);
    }

    /// Through the middle of the given eighths of the ring (odd eighths are
    /// mid-quarter), `ticks_per_step` apart.
    fn ride_around(track: &mut Track, quarters: &[i64], ticks_per_step: u64) -> Vec<u32> {
        let radius = (TRACK_RADIUS_INNER_MU + TRACK_RADIUS_OUTER_MU) / 2;
        let mut tick = 100;
        let mut laps = Vec::new();
        for &eighth in quarters {
            // Mid-quarter points, at odd eighths of a turn.
            let (sin, cos) = sin_cos((eighth.rem_euclid(8)) * PI / 4);
            let one = i64::from(ONE);
            let point = offset(
                track_center(),
                (i64::from(radius) * sin / one) as i32,
                (i64::from(radius) * cos / one) as i32,
            );
            assert!(on_track(point));
            if let Some(ticks) = track.update(point, true, tick) {
                laps.push(ticks);
            }
            tick += ticks_per_step;
        }
        laps
    }

    #[test]
    fn laps_count_one_way_round() {
        let mut track = Track::default();
        // Counterclockwise from the first quarter: the clock starts at the
        // first crossing, and a lap is four more.
        let laps = ride_around(&mut track, &[1, 3, 5, 7, 9, 11, 13, 15, 17, 19], 60);
        assert_eq!(laps, [240, 240]);
        assert_eq!((track.laps, track.best_lap_ticks), (2, 240));
        // Clockwise counts too, and cutting across the middle starts over.
        let mut track = Track::default();
        let laps = ride_around(&mut track, &[1, -1, -3, 1, -1, -3, -5, -7, -9], 30);
        assert_eq!(laps, [120]);
        // Off the bike, the lap is forgotten.
        track.update(track_center(), true, 2_000);
        assert_eq!(track.lap, None);
        assert!(track.check(2_000, false).is_ok());
    }
}
