// Distribute the space above each column's word width according to its remaining
// demand. Short columns reach their preferred width before prose columns do.
pub fn widths(minimums: &[f64], preferred: &[f64], available: f64) -> Vec<f64> {
    let minimum_total: f64 = minimums.iter().sum();
    if minimum_total > available + 0.001 {
        let equal = available / minimums.len().max(1) as f64;
        // Keep some width for short columns even when a long token forces wrapping.
        return minimums
            .iter()
            .map(|minimum| (equal + minimum * available / minimum_total) / 2.0)
            .collect();
    }
    let demand: Vec<_> = preferred
        .iter()
        .zip(minimums)
        .map(|(ideal, minimum)| (ideal - minimum).max(0.0))
        .collect();
    let spare = available - minimum_total;
    let demand_total: f64 = demand.iter().sum();
    if demand_total <= spare {
        let extra = (spare - demand_total) / minimums.len().max(1) as f64;
        return minimums
            .iter()
            .zip(demand)
            .map(|(minimum, demand)| minimum + demand + extra)
            .collect();
    }
    let mut lower = 0.0;
    let mut upper = demand.iter().copied().fold(0.0, f64::max).sqrt();
    for _ in 0..28 {
        let scale = (lower + upper) / 2.0;
        let used: f64 = demand.iter().map(|d| d.min(scale * d.sqrt())).sum();
        if used > spare {
            upper = scale
        } else {
            lower = scale
        }
    }
    minimums
        .iter()
        .zip(demand)
        .map(|(minimum, d)| minimum + d.min(lower * d.sqrt()))
        .collect()
}

pub fn compact_value(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty()
        && text.len() <= 26
        && text.chars().any(|ch| ch.is_ascii_digit())
        && (text.chars().all(|ch| {
            ch.is_ascii_digit()
                || ch.is_whitespace()
                || matches!(
                    ch,
                    '+' | '-' | '−' | '.' | ',' | '/' | ':' | '%' | '€' | '$' | '£'
                )
        }) || !text.chars().any(char::is_whitespace)
            || short_date(text))
}

fn short_date(text: &str) -> bool {
    let mut parts = text.split_whitespace();
    let (Some(a), Some(b)) = (parts.next(), parts.next()) else {
        return false;
    };
    let day = |value: &str| {
        value
            .trim_end_matches([',', '.'])
            .parse::<u8>()
            .is_ok_and(|value| (1..=31).contains(&value))
    };
    let month = |value: &str| {
        let value = value.trim_end_matches('.');
        (3..=4).contains(&value.chars().count()) && value.chars().all(char::is_alphabetic)
    };
    ((month(a) && day(b)) || (day(a) && month(b)))
        && parts
            .next()
            .is_none_or(|year| year.len() == 4 && year.bytes().all(|ch| ch.is_ascii_digit()))
        && parts.next().is_none()
}

/// Partition measured column widths (including minimum padding) in source order.
/// Greedy packing finds the fewest bands. Work backwards to share columns with
/// a sparse last band without exceeding the budget or adding another band.
pub fn column_groups(widths: &[f64], available: f64, repeat_key: bool) -> Vec<Vec<usize>> {
    let key = usize::from(repeat_key && widths.len() > 1);
    let budget = available - widths[..key].iter().sum::<f64>();
    let mut starts = vec![key];
    let mut used = 0.0;
    for (i, &width) in widths.iter().enumerate().skip(key) {
        if used + width > budget && i > *starts.last().unwrap() {
            starts.push(i);
            used = 0.0;
        }
        used += width;
    }
    let mut end = widths.len();
    for i in (1..starts.len()).rev() {
        let target = (end - key).div_ceil(i + 1);
        let mut start = starts[i].min(end - 1);
        let mut used = widths[start..end].iter().sum::<f64>();
        while end - start < target
            && start > starts[i - 1] + 1
            && used + widths[start - 1] <= budget
        {
            start -= 1;
            used += widths[start];
        }
        starts[i] = start;
        end = start;
    }
    starts.push(widths.len());
    starts
        .windows(2)
        .map(|pair| (0..key).chain(pair[0]..pair[1]).collect())
        .collect()
}

/// Find the largest set of calculation tables whose column minima fit one grid.
/// The middle minimum is zero when formulas are hidden. Padding is already
/// reserved. Never let a table which cannot fit on its own influence the grid.
pub fn common_grid(minima: &[[f64; 3]], available: f64) -> Vec<bool> {
    let fits = |m: &[f64; 3]| m.iter().sum::<f64>() <= available + 0.001;
    let mut largest = [0.0_f64; 3];
    let mut labels = Vec::new();
    for m in minima.iter().filter(|m| fits(m)) {
        for (max, &width) in largest.iter_mut().zip(m) {
            *max = max.max(width);
        }
        labels.push(m[0]);
    }
    if fits(&largest) || labels.is_empty() {
        return minima.iter().map(fits).collect();
    }

    // Only a conflict between individually feasible tables needs a search.
    // For each possible widest label, the formula column must lie between
    // its own minimum and the space left after reserving the result. Sweep
    // closed intervals to maximise overlap, resolving ties by smaller widths.
    labels.sort_unstable_by(f64::total_cmp);
    labels.dedup();
    let mut best = (0, 0., 0.);
    let mut events = Vec::new();
    for label in labels {
        events.clear();
        for &[left, middle, right] in minima {
            let end = available + 0.001 - label - right;
            if left <= label && middle <= end {
                events.push((middle, false));
                events.push((end, true));
            }
        }
        events.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut active = 0;
        for &(middle, close) in &events {
            if close {
                active -= 1;
            } else {
                active += 1;
                if active > best.0 {
                    best = (active, label, middle);
                }
            }
        }
    }
    let (_, label, formula) = best;
    minima
        .iter()
        .map(|&[l, m, r]| l <= label && m <= formula && formula <= available + 0.001 - label - r)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_excludes_only_incompatible_tables_regardless_of_order() {
        let mut minima = [
            [40., 20., 15.],
            [15., 40., 15.],
            [10., 20., 20.],
            [40., 40., 40.],
        ];
        assert_eq!(common_grid(&minima, 100.), [true, true, true, false]);
        // This table fits by itself but conflicts with both wider columns.
        minima[3] = [30., 30., 40.];
        assert_eq!(common_grid(&minima, 100.), [true, true, true, false]);
        minima.reverse();
        assert_eq!(common_grid(&minima, 100.), [false, true, true, true]);
        assert_eq!(common_grid(&minima, 120.), [true; 4]);
        assert_eq!(common_grid(&minima, 10.), [false; 4]);
    }

    #[test]
    fn bands_balance_measured_columns_and_only_repeat_a_key() {
        let bands = column_groups(&[50.; 13], 500., false);
        assert_eq!(bands.iter().map(Vec::len).collect::<Vec<_>>(), [6, 7]);
        assert_eq!(bands.concat(), (0..13).collect::<Vec<_>>());
        let widths = [60., 40., 70., 55., 33., 80., 90., 42.];
        let bands = column_groups(&widths, 200., true);
        assert!(bands.iter().all(|band| band[0] == 0
            && band.len() > 1
            && band.iter().map(|&i| widths[i]).sum::<f64>() <= 200.));
        assert_eq!(
            bands
                .iter()
                .flat_map(|band| band[1..].iter().copied())
                .collect::<Vec<_>>(),
            (1..widths.len()).collect::<Vec<_>>()
        );
        assert_eq!(
            column_groups(&[350., 30., 50.], 120., false),
            [vec![0], vec![1, 2]]
        );
    }

    #[test]
    fn prose_gets_the_space_compact_values_do_not_need() {
        let result = widths(&[45.0, 29.0, 60.0], &[400.0, 29.0, 60.0], 350.0);
        assert!((result.iter().sum::<f64>() - 350.0).abs() < 0.001);
        assert!(result[0] > 250.0);
        assert!(result[1] >= 29.0 && result[2] >= 60.0);
        let crowded = widths(&[120.0, 18.0, 100.0], &[150.0, 24.0, 400.0], 160.0);
        assert!((crowded.iter().sum::<f64>() - 160.0).abs() < 0.001);
        assert!(crowded[1] > 18.0);
    }
}
