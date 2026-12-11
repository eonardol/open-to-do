use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ordering {
    #[serde(default)]
    pub views: BTreeMap<String, ViewOrdering>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ViewOrdering {
    #[serde(default)]
    pub manual: bool,
    #[serde(default)]
    pub task_ids: Vec<String>,
}

/// Moves the element at `from` before the element originally at `target`.
/// `None` moves it to the end. Indices are validated before mutating the vector.
pub fn move_item_before<T>(items: &mut Vec<T>, from: usize, target: Option<usize>) -> bool {
    if from >= items.len() || target == Some(from) || target.is_some_and(|to| to >= items.len()) {
        return false;
    }
    let item = items.remove(from);
    if let Some(target) = target {
        let adjusted = if from < target { target - 1 } else { target };
        items.insert(adjusted, item);
    } else {
        items.push(item);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reorder_forward_and_backward() {
        let mut values = vec!["a", "b", "c", "d"];
        assert!(move_item_before(&mut values, 0, Some(3)));
        assert_eq!(values, ["b", "c", "a", "d"]);
        assert!(move_item_before(&mut values, 3, Some(0)));
        assert_eq!(values, ["d", "b", "c", "a"]);
    }

    #[test]
    fn reorder_to_end_and_reject_invalid_moves() {
        let mut values = vec![1, 2, 3];
        assert!(move_item_before(&mut values, 0, None));
        assert_eq!(values, [2, 3, 1]);
        assert!(!move_item_before(&mut values, 1, Some(1)));
        assert!(!move_item_before(&mut values, 1, Some(9)));
        assert!(!move_item_before(&mut values, 9, None));
    }
}
