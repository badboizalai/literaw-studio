//! Bài toán gán tối ưu (Hungarian, O(n²m)) và ghép hộp theo IoU.

/// IoU của hai hộp `[x, y, w, h]`.
#[must_use]
pub fn iou(a: [f32; 4], b: [f32; 4]) -> f64 {
    let (ax2, ay2, bx2, by2) = (a[0] + a[2], a[1] + a[3], b[0] + b[2], b[1] + b[3]);
    let iw = (ax2.min(bx2) - a[0].max(b[0])).max(0.0);
    let ih = (ay2.min(by2) - a[1].max(b[1])).max(0.0);
    let inter = f64::from(iw) * f64::from(ih);
    let union = f64::from(a[2]) * f64::from(a[3]) + f64::from(b[2]) * f64::from(b[3]) - inter;
    if union <= 0.0 { 0.0 } else { inter / union }
}

/// Gán tối thiểu tổng chi phí; `cost` là ma trận `n × m` với `n ≤ m`. Trả cột của từng hàng.
#[allow(clippy::many_single_char_names)] // ký hiệu chuẩn của thuật toán
fn assign(cost: &[Vec<f64>], n: usize, m: usize) -> Vec<usize> {
    let inf = f64::INFINITY;
    let mut u = vec![0.0; n + 1];
    let mut v = vec![0.0; m + 1];
    let mut p = vec![0usize; m + 1];
    let mut way = vec![0usize; m + 1];
    for i in 1..=n {
        p[0] = i;
        let mut j0 = 0;
        let mut minv = vec![inf; m + 1];
        let mut used = vec![false; m + 1];
        loop {
            used[j0] = true;
            let i0 = p[j0];
            let mut delta = inf;
            let mut j1 = 0;
            for j in 1..=m {
                if !used[j] {
                    let cur = cost[i0 - 1][j - 1] - u[i0] - v[j];
                    if cur < minv[j] {
                        minv[j] = cur;
                        way[j] = j0;
                    }
                    if minv[j] < delta {
                        delta = minv[j];
                        j1 = j;
                    }
                }
            }
            for j in 0..=m {
                if used[j] {
                    u[p[j]] += delta;
                    v[j] -= delta;
                } else {
                    minv[j] -= delta;
                }
            }
            j0 = j1;
            if p[j0] == 0 {
                break;
            }
        }
        loop {
            let j1 = way[j0];
            p[j0] = p[j1];
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }
    let mut ans = vec![0; n];
    for j in 1..=m {
        if p[j] != 0 {
            ans[p[j] - 1] = j - 1;
        }
    }
    ans
}

/// Ghép hộp GT với hộp dự đoán: Hungarian trên `1 − IoU`, chỉ giữ cặp IoU ≥ `min_iou`.
/// Trả các cặp `(chỉ số gt, chỉ số pred)`.
#[must_use]
pub fn match_boxes(gt: &[[f32; 4]], pred: &[[f32; 4]], min_iou: f64) -> Vec<(usize, usize)> {
    if gt.is_empty() || pred.is_empty() {
        return Vec::new();
    }
    // Cặp dưới ngưỡng bị phạt nặng để ưu tiên nhiều cặp hợp lệ nhất rồi mới tới tổng IoU.
    let big = 10.0;
    let iou_of = |g: usize, p: usize| iou(gt[g], pred[p]);
    let cost_of = |g: usize, p: usize| {
        let i = iou_of(g, p);
        if i >= min_iou { 1.0 - i } else { big }
    };
    let transpose = gt.len() > pred.len();
    let (n, m) = if transpose {
        (pred.len(), gt.len())
    } else {
        (gt.len(), pred.len())
    };
    let cost: Vec<Vec<f64>> = (0..n)
        .map(|r| {
            (0..m)
                .map(|c| {
                    if transpose {
                        cost_of(c, r)
                    } else {
                        cost_of(r, c)
                    }
                })
                .collect()
        })
        .collect();
    assign(&cost, n, m)
        .into_iter()
        .enumerate()
        .map(|(r, c)| if transpose { (c, r) } else { (r, c) })
        .filter(|&(g, p)| iou_of(g, p) >= min_iou)
        .collect()
}
