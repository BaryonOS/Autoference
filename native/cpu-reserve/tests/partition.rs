use autoference_cpu_reserve::{from_masks, plan};

#[test]
fn every_allowed_thread_is_accounted_for_exactly_once() {
    let ids = [2, 4, 8, 70];
    for cores in [
        vec![vec![2], vec![4], vec![8]],
        vec![vec![2], vec![4], vec![8, 71]],
        vec![vec![2], vec![4, 8], vec![8, 70]],
        vec![vec![2, 4], vec![8, 70], vec![]],
    ] {
        assert!(plan(&ids, cores, vec![]).is_none());
    }
    let reserve = plan(&ids, vec![vec![70, 8], vec![2], vec![4]], vec![]).unwrap();
    assert_eq!(reserve.reserved, [8, 70]);
    assert_eq!(reserve.all, [2, 4]);
    assert_eq!(reserve.physical, 2);
}

#[test]
fn duplicated_cache_reports_do_not_take_both_reserves_from_one_group() {
    let cores = [1, 2, 4, 8, 16, 32, 64, 128];
    let reserve = from_masks(255, &cores, &[15, 15, 240]).unwrap();
    assert_eq!(reserve.reserved, [3, 7]);
    assert_eq!(reserve.all, [0, 1, 2, 4, 5, 6]);
}

#[test]
fn cache_ties_follow_the_first_allowed_cpu_on_both_paths() {
    let ids = (0..4).collect::<Vec<_>>();
    let groups = ids.iter().map(|&id| vec![id]).collect();
    let direct = plan(&ids, groups, vec![vec![2, 3], vec![1, 0]]).unwrap();
    assert_eq!(direct, from_masks(15, &[1, 2, 4, 8], &[12, 3]).unwrap());
    assert_eq!(direct.reserved, [1]);
}

#[test]
fn equivalent_hints_are_one_cache_after_restricting_to_allowed_cpus() {
    let ids = (0..8).collect::<Vec<_>>();
    let groups = ids.iter().map(|&id| vec![id]).collect();
    let caches = vec![vec![0, 1, 2, 3], vec![3, 2, 1, 0, 8], vec![4, 5, 6, 7]];
    assert_eq!(plan(&ids, groups, caches).unwrap().reserved, [3, 7]);
}
