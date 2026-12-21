//! Files two or more enabled mods provide. Later mods in the load order
//! win, as in the overlay, where they sit on top.

use std::collections::BTreeMap;

/// One file several mods provide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    /// As the winning mod spells it.
    pub path: String,
    pub winner: i64,
    /// Lower in the load order: their copy is hidden.
    pub hidden: Vec<i64>,
}

/// Conflicts between `mods`, given lowest priority first as `(id, files)`.
/// Paths compare without case: Windows games, also under Proton, do.
pub fn find(mods: &[(i64, Vec<String>)]) -> Vec<Conflict> {
    let mut providers: BTreeMap<String, (String, Vec<i64>)> = BTreeMap::new();
    for (mod_id, files) in mods {
        for file in files {
            let entry = providers
                .entry(file.to_lowercase())
                .or_insert_with(|| (file.clone(), Vec::new()));
            entry.0.clone_from(file);
            entry.1.push(*mod_id);
        }
    }
    providers
        .into_values()
        .filter_map(|(path, mut ids)| {
            let winner = ids.pop()?;
            (!ids.is_empty()).then_some(Conflict {
                path,
                winner,
                hidden: ids,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_mods_win_and_case_is_ignored() {
        let mods = vec![
            (1, vec!["Data/rock.dds".to_owned(), "readme.txt".to_owned()]),
            (2, vec!["data/ROCK.dds".to_owned()]),
            (3, vec!["Data/rock.dds".to_owned(), "other.txt".to_owned()]),
        ];
        let conflicts = find(&mods);
        assert_eq!(
            conflicts,
            [Conflict {
                path: "Data/rock.dds".to_owned(),
                winner: 3,
                hidden: vec![1, 2],
            }]
        );
    }

    #[test]
    fn no_overlap_means_no_conflict() {
        assert!(find(&[(1, vec!["a".to_owned()]), (2, vec!["b".to_owned()])]).is_empty());
    }
}
