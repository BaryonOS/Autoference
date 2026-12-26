use autoference_parameter_domain::objective::{
    dominates, Direction, Interval, Limit, Metric, ObjectiveScope, Prediction,
};

fn scope() -> ObjectiveScope {
    ObjectiveScope {
        domain: "generated".into(),
        workload: "layout".into(),
        protocol: "fixed-v1".into(),
        objective: "responsive".into(),
        metrics: vec![
            Metric {
                name: "rate".into(),
                unit: "pages/s".into(),
                direction: Direction::Maximize,
                limit: Some(Limit::AtLeast(1.0)),
            },
            Metric {
                name: "latency".into(),
                unit: "ms".into(),
                direction: Direction::Minimize,
                limit: Some(Limit::AtMost(10.0)),
            },
        ],
    }
}

fn range(lower: f64, upper: f64) -> Interval {
    Interval {
        lower,
        estimate: (lower + upper) / 2.0,
        upper,
    }
}

#[test]
fn compare_only_when_every_possible_pair_meets_the_objective() {
    let a = scope();
    let b = a.clone();
    let ranges: Vec<_> = (1..=4)
        .flat_map(|x| (x..=4).map(move |y| range(x as f64, y as f64)))
        .collect();
    let pairs: Vec<_> = ranges
        .iter()
        .flat_map(|x| ranges.iter().map(move |y| [*x, *y]))
        .collect();
    // Enumerate concrete outcomes independently of the interval comparison.
    let outcomes = |pair: &[Interval; 2]| {
        let values = |v: Interval| v.lower as u8..=v.upper as u8;
        let times = values(pair[1]);
        values(pair[0]).flat_map(move |rate| times.clone().map(move |time| (rate, time)))
    };
    for x in &pairs {
        for y in &pairs {
            let better =
                outcomes(x).all(|a| outcomes(y).all(|b| a != b && a.0 >= b.0 && a.1 <= b.1));
            assert_eq!(
                a.assess(x).unwrap().dominates(&b.assess(y).unwrap()),
                Some(better)
            );
        }
    }
}

#[test]
fn wrong_units_and_missing_or_ineligible_ranges_abstain() {
    let s = scope();
    let v = [range(1.0, 3.0), range(6.0, 10.0)];
    let valid = s.assess(&v).unwrap();
    let mut other = s.clone();
    other.metrics[1].unit = "us".into();
    assert_eq!(valid.dominates(&other.assess(&v).unwrap()), None);
    let p = Prediction {
        scope: other,
        intervals: v.to_vec(),
    };
    assert!(p.assess(&s).is_none());
    assert_eq!(
        dominates(
            &p,
            &Prediction {
                scope: s.clone(),
                intervals: v.to_vec()
            }
        ),
        None
    );
    assert!(s.assess(&v[..1]).is_none());
    for bad in [
        [range(0.9, 3.0), v[1]],
        [v[0], range(6.0, 10.1)],
        [range(2.0, 1.0), v[1]],
        [v[0], range(2.0, f64::NAN)],
    ] {
        assert!(s.assess(&bad).is_none());
    }
    let mut duplicate = s.clone();
    duplicate.metrics[1].name = "rate".into();
    assert!(duplicate.assess(&v).is_none());
}
