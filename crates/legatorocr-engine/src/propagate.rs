//! `--propagate-examples OUT.lgr` (with `--project IN.lgr`): learn the content-box correction
//! from the sheets you corrected by hand and propose it for the rest. In a book the detected box
//! is usually wrong the same way on every left page and the same other way on every right page
//! (a running head left out, a shadow by the spine taken in), so the sheets are grouped by
//! parity; in a group where at least two corrected sheets agree to within 3 mm on every edge, the
//! median correction is written to the group's uncorrected sheets. The result goes to a NEW
//! project file and every proposal is listed, so nothing is applied unseen: open OUT.lgr, look,
//! and keep or undo.
//!
//! Limits: only the content-box adjustment (`adjust` of a sheet), only by odd/even position in the
//! project; per-half adjustments of split spreads are left alone; a group whose examples
//! disagree, or with a single example, gets nothing (and the report says so).

use crate::project::Project;

#[derive(Debug, Clone, PartialEq)]
pub struct Proposal {
    /// Sheet index in the project, from 0.
    pub sheet: usize,
    pub adjust_mm: [f32; 4],
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Outcome {
    pub proposals: Vec<Proposal>,
    /// One line per group: what was learned, or why nothing was.
    pub notes: Vec<String>,
}

const TOLERANCE_MM: f32 = 3.0;

fn median(mut v: Vec<f32>) -> f32 {
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

/// Fill the uncorrected sheets of `p` from its corrected ones and say what was done.
pub fn propagate(p: &mut Project) -> Outcome {
    let mut out = Outcome::default();
    for (parity, name) in [
        (0usize, "odd sheets (1st, 3rd, ...)"),
        (1, "even sheets (2nd, 4th, ...)"),
    ] {
        let idx: Vec<usize> = (0..p.sheets.len()).filter(|i| i % 2 == parity).collect();
        let ex: Vec<[f32; 4]> = idx
            .iter()
            .map(|i| p.sheets[*i].1.content_adjust_mm)
            .filter(|a| *a != [0.0; 4])
            .collect();
        let todo: Vec<usize> = idx
            .iter()
            .copied()
            .filter(|i| p.sheets[*i].1.content_adjust_mm == [0.0; 4])
            .collect();
        if ex.len() < 2 {
            out.notes.push(format!(
                "{name}: {} corrected sheet(s); two that agree are needed, nothing proposed",
                ex.len()
            ));
            continue;
        }
        let spread = (0..4)
            .map(|k| {
                let v: Vec<f32> = ex.iter().map(|a| a[k]).collect();
                v.iter().cloned().fold(f32::MIN, f32::max)
                    - v.iter().cloned().fold(f32::MAX, f32::min)
            })
            .fold(0.0f32, f32::max);
        if spread > TOLERANCE_MM {
            out.notes.push(format!("{name}: the {} corrected sheets differ by up to {spread:.1} mm (more than {TOLERANCE_MM} mm), nothing proposed", ex.len()));
            continue;
        }
        let adj: [f32; 4] = std::array::from_fn(|k| {
            (median(ex.iter().map(|a| a[k]).collect()) * 10.0).round() / 10.0
        });
        out.notes.push(format!("{name}: {} examples agree to within {spread:.1} mm; adjust {},{},{},{} mm proposed for {} sheet(s)", ex.len(), adj[0], adj[1], adj[2], adj[3], todo.len()));
        for i in todo {
            p.sheets[i].1.content_adjust_mm = adj;
            out.proposals.push(Proposal {
                sheet: i,
                adjust_mm: adj,
            });
        }
    }
    out.proposals.sort_by_key(|q| q.sheet);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(adj: &[[f32; 4]]) -> Project {
        let mut p = Project::default();
        for (i, a) in adj.iter().enumerate() {
            let s = crate::project::SheetAdj {
                content_adjust_mm: *a,
                ..Default::default()
            };
            p.sheets
                .push((std::path::PathBuf::from(format!("p{i:03}.png")), s));
        }
        p
    }

    #[test]
    fn two_agreeing_examples_fill_their_parity_group_only() {
        let z = [0.0; 4];
        let mut p = project(&[
            [0.0, -8.0, 0.0, 0.0],
            z,
            [0.0, -9.0, 0.5, 0.0],
            z,
            z,
            [5.0, 0.0, 0.0, 0.0],
            z,
        ]);
        let o = propagate(&mut p);
        // odd group (sheets 0, 2, 4, 6): examples 0 and 2 -> median for 4 and 6; even group has one example
        assert_eq!(
            o.proposals.iter().map(|q| q.sheet).collect::<Vec<_>>(),
            vec![4, 6]
        );
        assert_eq!(o.proposals[0].adjust_mm, [0.0, -8.5, 0.3, 0.0]);
        assert_eq!(p.sheets[4].1.content_adjust_mm, [0.0, -8.5, 0.3, 0.0]);
        assert_eq!(p.sheets[1].1.content_adjust_mm, z);
        assert_eq!(
            p.sheets[0].1.content_adjust_mm,
            [0.0, -8.0, 0.0, 0.0],
            "examples are not touched"
        );
        assert!(o.notes[1].contains("1 corrected sheet"));
        // and the result survives the project text format
        let again = Project::parse(&p.to_text(None), None).expect("parses");
        assert_eq!(again.sheets[6].1.content_adjust_mm, [0.0, -8.5, 0.3, 0.0]);
    }

    #[test]
    fn disagreeing_examples_propose_nothing() {
        let z = [0.0; 4];
        let mut p = project(&[[0.0, -8.0, 0.0, 0.0], z, [0.0, 4.0, 0.0, 0.0], z, z]);
        let o = propagate(&mut p);
        assert!(o.proposals.is_empty());
        assert!(o.notes[0].contains("differ by up to 12.0 mm"));
        assert_eq!(p.sheets[4].1.content_adjust_mm, z);
    }
}
