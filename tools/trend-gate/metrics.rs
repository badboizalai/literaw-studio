#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Pass,
    Fail,
    Pending,
}

#[derive(Clone, Copy, Debug)]
pub struct FaceMetrics {
    pub before_hue: f64,
    pub after_hue: f64,
    pub delta_l: f64,
    pub newly_clipped: usize,
    pub pixels: usize,
    pub nonfinite: usize,
}

fn shortest_arc(a: f64, b: f64) -> f64 {
    ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs()
}

fn distance_to_skin_band(hue: f64) -> f64 {
    let hue = hue.rem_euclid(360.0);
    if (42.0..=55.0).contains(&hue) {
        0.0
    } else {
        shortest_arc(hue, 42.0).min(shortest_arc(hue, 55.0))
    }
}

pub fn face_status(m: FaceMetrics, intentional_cast: bool, corporate: bool) -> Status {
    if m.pixels == 0 {
        return Status::Pending;
    }
    let max_delta_l = if corporate { 4.0 } else { 8.0 };
    let hue_ok = intentional_cast
        || (shortest_arc(m.before_hue, m.after_hue) <= 8.0
            && distance_to_skin_band(m.after_hue) <= distance_to_skin_band(m.before_hue));
    if m.nonfinite == 0
        && m.delta_l.abs() <= max_delta_l
        && m.newly_clipped <= m.pixels / 200
        && hue_ok
    {
        Status::Pass
    } else {
        Status::Fail
    }
}

pub fn measure_face(
    before: &[[f64; 3]],
    after: &[[f64; 3]],
    newly_clipped: &[bool],
    skin: &[bool],
) -> Option<FaceMetrics> {
    if before.len() != after.len()
        || before.len() != newly_clipped.len()
        || before.len() != skin.len()
    {
        return None;
    }
    let (mut before_sum, mut after_sum) = ([0.0; 3], [0.0; 3]);
    let (mut pixels, mut clip, mut nonfinite) = (0, 0, 0);
    for (((&a, &b), &clipped), &keep) in before.iter().zip(after).zip(newly_clipped).zip(skin) {
        if !keep {
            continue;
        }
        pixels += 1;
        clip += usize::from(clipped);
        if a.into_iter().chain(b).any(|v| !v.is_finite()) {
            nonfinite += 1;
            continue;
        }
        for c in 0..3 {
            before_sum[c] += a[c];
            after_sum[c] += b[c];
        }
    }
    if pixels == 0 {
        return None;
    }
    let hue = |[_, a, b]: [f64; 3]| b.atan2(a).to_degrees();
    #[allow(clippy::cast_precision_loss)] // a frame's pixel count fits the f64 mantissa
    let delta_l = (after_sum[0] - before_sum[0]) / (pixels - nonfinite).max(1) as f64;
    Some(FaceMetrics {
        before_hue: hue(before_sum),
        after_hue: hue(after_sum),
        delta_l,
        newly_clipped: clip,
        pixels,
        nonfinite,
    })
}

pub fn background_status(nonfinite: usize, newly_clipped: usize, pixels: usize) -> Status {
    if pixels == 0 {
        Status::Pending
    } else if nonfinite > 0 || newly_clipped > pixels / 100 {
        Status::Fail
    } else {
        Status::Pass
    }
}

pub type Group = (usize, usize); // expected faces, passing faces

pub fn monk_gap_ok(groups: [Group; 4]) -> bool {
    if groups
        .iter()
        .any(|&(total, pass)| total == 0 || pass > total)
    {
        return false;
    }
    for (i, &(total_a, pass_a)) in groups.iter().enumerate() {
        for &(total_b, pass_b) in &groups[i + 1..] {
            // Cross multiply to keep an exact inclusive 5 percentage point boundary.
            let denom = (total_a as u128) * (total_b as u128);
            let diff = ((pass_a as u128) * (total_b as u128))
                .abs_diff((pass_b as u128) * (total_a as u128));
            if diff > denom / 20 {
                return false;
            }
        }
    }
    true
}

pub fn run_status(groups: [Group; 4], backgrounds: &[Status], complete: bool) -> Status {
    if !complete
        || backgrounds.is_empty()
        || backgrounds.contains(&Status::Pending)
        || groups.iter().any(|&(total, _)| total == 0)
    {
        Status::Pending
    } else if !monk_gap_ok(groups)
        || groups.iter().any(|&(total, pass)| total != pass)
        || backgrounds.contains(&Status::Fail)
    {
        Status::Fail
    } else {
        Status::Pass
    }
}

#[cfg(test)]
#[path = "metrics_tests.rs"]
mod tests;
