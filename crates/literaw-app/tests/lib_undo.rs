use literaw_app::library::undo::{MAX_STEPS, UndoStack};
use proptest::prelude::*;

#[derive(Clone, Debug, PartialEq)]
struct Edit {
    idx: usize,
    before: u8,
    after: u8,
}

// TC-UNIT-LIB-006
proptest! {
    #[test]
    fn undo_all_restores_initial_state(
        init in prop::array::uniform4(0u8..=5),
        ops in prop::collection::vec((0usize..4, 0u8..=5), 0..=MAX_STEPS),
    ) {
        let mut state = init;
        let mut stack = UndoStack::new();
        for (idx, value) in ops {
            stack.push(Edit { idx, before: state[idx], after: value });
            state[idx] = value;
        }
        while let Some(e) = stack.undo() {
            state[e.idx] = e.before;
        }
        prop_assert_eq!(state, init);
    }
}

// TC-UNIT-LIB-006
#[test]
fn push_after_undo_clears_redo() {
    let mut s = UndoStack::new();
    s.push(1);
    s.push(2);
    assert_eq!(s.undo(), Some(&2));
    s.push(3);
    assert_eq!(s.redo(), None);
    assert_eq!(s.undo(), Some(&3));
    assert_eq!(s.undo(), Some(&1));
    assert_eq!(s.undo(), None);
}

// TC-UNIT-LIB-006
#[test]
fn keeps_at_most_max_steps_dropping_oldest() {
    let mut s = UndoStack::new();
    for i in 0..=MAX_STEPS {
        s.push(i);
    }
    let undone: Vec<usize> = std::iter::from_fn(|| s.undo().copied()).collect();
    assert_eq!(undone.len(), MAX_STEPS);
    assert_eq!(undone.first(), Some(&MAX_STEPS));
    assert_eq!(undone.last(), Some(&1));
}

// TC-UNIT-LIB-006
#[test]
fn redo_replays_in_original_order() {
    let mut s = UndoStack::new();
    s.push('a');
    s.push('b');
    assert_eq!(s.undo(), Some(&'b'));
    assert_eq!(s.undo(), Some(&'a'));
    assert_eq!(s.redo(), Some(&'a'));
    assert_eq!(s.redo(), Some(&'b'));
    assert_eq!(s.redo(), None);
}
