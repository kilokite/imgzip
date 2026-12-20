use std::cmp::Ordering;

/// Natural lexicographical comparison that orders embedded numbers numerically:
/// `img_2.jpg` < `img_10.jpg` < `img_100.jpg`.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut ai = a.as_bytes().iter().copied().peekable();
    let mut bi = b.as_bytes().iter().copied().peekable();

    loop {
        match (ai.peek(), bi.peek()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(&ac), Some(&bc)) => {
                if ac.is_ascii_digit() && bc.is_ascii_digit() {
                    // Collect full digit runs
                    let mut a_digits = Vec::new();
                    while let Some(&d) = ai.peek() {
                        if d.is_ascii_digit() {
                            a_digits.push(d);
                            ai.next();
                        } else {
                            break;
                        }
                    }
                    let mut b_digits = Vec::new();
                    while let Some(&d) = bi.peek() {
                        if d.is_ascii_digit() {
                            b_digits.push(d);
                            bi.next();
                        } else {
                            break;
                        }
                    }

                    // Strip leading zeros for numeric magnitude comparison
                    let a_trim = trim_leading_zeros(&a_digits);
                    let b_trim = trim_leading_zeros(&b_digits);
                    match a_trim.len().cmp(&b_trim.len()) {
                        Ordering::Equal => match a_trim.cmp(b_trim) {
                            Ordering::Equal => {
                                // Prefer shorter leading-zero representation deterministically
                                if a_digits.len() != b_digits.len() {
                                    return a_digits.len().cmp(&b_digits.len());
                                }
                            }
                            ord => return ord,
                        },
                        ord => return ord,
                    }
                } else {
                    ai.next();
                    bi.next();
                    let al = ac.to_ascii_lowercase();
                    let bl = bc.to_ascii_lowercase();
                    if al != bl {
                        return al.cmp(&bl);
                    }
                }
            }
        }
    }
}

fn trim_leading_zeros(digits: &[u8]) -> &[u8] {
    let first_non_zero = digits
        .iter()
        .position(|&b| b != b'0')
        .unwrap_or(digits.len());
    &digits[first_non_zero..]
}

/// Compact 8x8 RGB perceptual signature (192 bytes) used for fast similarity ordering.
pub type ThumbnailSig = [u8; 192];

/// Compute an 8x8 average-pooled RGB thumbnail from packed RGB8 or RGBA8 pixels.
pub fn compute_thumbnail_sig(
    pixels: &[u8],
    width: u32,
    height: u32,
    has_alpha: bool,
) -> ThumbnailSig {
    let mut sig = [0u8; 192];
    if width == 0 || height == 0 {
        return sig;
    }
    let stride = if has_alpha { 4usize } else { 3usize };
    let w = width as usize;
    let h = height as usize;

    for ty in 0..8usize {
        let y0 = ty * h / 8;
        let y1 = ((ty + 1) * h / 8).max(y0 + 1).min(h);
        for tx in 0..8usize {
            let x0 = tx * w / 8;
            let x1 = ((tx + 1) * w / 8).max(x0 + 1).min(w);

            let mut sr: u64 = 0;
            let mut sg: u64 = 0;
            let mut sb: u64 = 0;
            let mut count: u64 = 0;

            // Stride sampling for huge images keeps this sub-millisecond
            let step_y = ((y1 - y0) / 8).max(1);
            let step_x = ((x1 - x0) / 8).max(1);

            let mut y = y0;
            while y < y1 {
                let row_off = y * w * stride;
                let mut x = x0;
                while x < x1 {
                    let off = row_off + x * stride;
                    sr += pixels[off] as u64;
                    sg += pixels[off + 1] as u64;
                    sb += pixels[off + 2] as u64;
                    count += 1;
                    x += step_x;
                }
                y += step_y;
            }

            let out_idx = (ty * 8 + tx) * 3;
            if let Some(r) = sr.checked_div(count) {
                sig[out_idx] = r as u8;
                sig[out_idx + 1] = sg.checked_div(count).unwrap_or(0) as u8;
                sig[out_idx + 2] = sb.checked_div(count).unwrap_or(0) as u8;
            }
        }
    }
    sig
}

#[inline]
fn sig_l1_distance(a: &ThumbnailSig, b: &ThumbnailSig) -> u32 {
    let mut acc: u32 = 0;
    for i in 0..192 {
        acc += a[i].abs_diff(b[i]) as u32;
    }
    acc
}

/// Reorder indices `0..sigs.len()` using greedy nearest-neighbor chaining on thumbnail distance.
///
/// For very large buckets (`N > 2048`), restricts each search to a sliding window of unvisited
/// candidates so runtime stays bounded and predictable.
pub fn smart_sort_indices(sigs: &[ThumbnailSig]) -> Vec<usize> {
    let n = sigs.len();
    if n <= 2 {
        return (0..n).collect();
    }

    let mut remaining: Vec<usize> = (1..n).collect();
    let mut order = Vec::with_capacity(n);
    order.push(0);

    let max_scan = 2048usize;

    while !remaining.is_empty() {
        let cur_idx = *order.last().unwrap();
        let cur_sig = &sigs[cur_idx];

        let scan_len = remaining.len().min(max_scan);
        let mut best_pos = 0usize;
        let mut best_dist = u32::MAX;

        for (pos, &cand_idx) in remaining.iter().take(scan_len).enumerate() {
            let d = sig_l1_distance(cur_sig, &sigs[cand_idx]);
            if d < best_dist {
                best_dist = d;
                best_pos = pos;
                if d == 0 {
                    break;
                }
            }
        }

        let chosen = remaining.swap_remove(best_pos);
        order.push(chosen);
    }

    order
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_sort_handles_numbers() {
        let mut names = vec![
            "frame_100.jpg",
            "frame_2.jpg",
            "frame_10.jpg",
            "frame_1.jpg",
            "frame_02.jpg",
        ];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            names,
            vec![
                "frame_1.jpg",
                "frame_2.jpg",
                "frame_02.jpg",
                "frame_10.jpg",
                "frame_100.jpg"
            ]
        );
    }

    #[test]
    fn smart_sort_groups_similar_frames() {
        let dark = [10u8; 192];
        let dark2 = [12u8; 192];
        let bright = [240u8; 192];
        let bright2 = [238u8; 192];
        let sigs = vec![dark, bright, dark2, bright2];
        let order = smart_sort_indices(&sigs);
        // Starting from dark (0), next must be dark2 (2), then bright/bright2
        assert_eq!(order[0], 0);
        assert_eq!(order[1], 2);
        assert!(order[2] == 1 || order[2] == 3);
    }
}
