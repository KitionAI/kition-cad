//! Keeping a table's order in its records' `order` numbers, rewriting as few as possible
//! ([`assign_orders`]).

use std::collections::HashMap;

use kition_kit::kdm::list::longest_increasing;

/// `order` numbers for items in their new order, given each item's current number (`None`: a new
/// item): the longest run of current numbers already in increasing order is kept, the others get
/// numbers between their neighbours (after the last: one more; before the first: one less). So
/// appending, deleting, or moving one record writes at most one number. Falls back to `0, 1, 2…`
/// when the numbers between two neighbours run out of precision.
pub(crate) fn assign_orders(current: &[Option<f64>]) -> Vec<f64> {
    let known: Vec<(usize, f64)> = current.iter().enumerate().filter_map(|(i, v)| v.filter(|x| x.is_finite()).map(|x| (i, x))).collect();
    let values: Vec<f64> = known.iter().map(|(_, v)| *v).collect();
    let kept: HashMap<usize, f64> = longest_increasing(&values).into_iter().filter_map(|k| known.get(k).copied()).collect();
    let n = current.len();
    let mut out: Vec<f64> = vec![0.0; n];
    let mut i = 0;
    let mut prev: Option<f64> = None;
    while i < n {
        if let Some(v) = kept.get(&i) {
            if let Some(slot) = out.get_mut(i) {
                *slot = *v;
            }
            prev = Some(*v);
            i += 1;
            continue;
        }
        // A gap: positions i..j, before the next kept number (if any).
        let mut j = i;
        while j < n && !kept.contains_key(&j) {
            j += 1;
        }
        let next = kept.get(&j).copied();
        let len = (j - i) as f64;
        for (k, slot) in out.iter_mut().enumerate().take(j).skip(i) {
            let step = (k - i + 1) as f64;
            *slot = match (prev, next) {
                (Some(p), Some(q)) => p + (q - p) * step / (len + 1.0),
                (Some(p), None) => p + step,
                (None, Some(q)) => q - (len + 1.0 - step),
                (None, None) => step - 1.0,
            };
        }
        prev = out.get(j.saturating_sub(1)).copied().or(prev);
        i = j;
    }
    if out.windows(2).all(|w| matches!(w, [a, b] if a < b)) && out.iter().all(|v| v.is_finite()) { out } else { (0..n).map(|i| i as f64).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_keep_what_they_can() {
        // Appending: the others keep theirs, the new one goes after the last.
        assert_eq!(assign_orders(&[Some(0.0), Some(1.0), None]), vec![0.0, 1.0, 2.0]);
        // Deleting the middle one changes nothing else.
        assert_eq!(assign_orders(&[Some(0.0), Some(2.0)]), vec![0.0, 2.0]);
        // Moving the last to the front: one new number, before the first.
        assert_eq!(assign_orders(&[Some(2.0), Some(0.0), Some(1.0)]), vec![-1.0, 0.0, 1.0]);
        // Inserting between: halfway.
        assert_eq!(assign_orders(&[Some(0.0), None, Some(1.0)]), vec![0.0, 0.5, 1.0]);
        // Nothing known: 0, 1, 2.
        assert_eq!(assign_orders(&[None, None, None]), vec![0.0, 1.0, 2.0]);
        // Ties (two people appended at once) are not increasing: renumbered around the kept run.
        let out = assign_orders(&[Some(3.0), Some(3.0)]);
        assert!(out[0] < out[1]);
    }
}
