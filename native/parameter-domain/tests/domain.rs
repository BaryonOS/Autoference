use autoference_parameter_domain::{Bounds, Condition, Domain, Parameter, Setting, Settings};

#[test]
fn proposals_must_match_the_active_domain_exactly() {
    let domain = Domain::new(vec![
        Parameter {
            name: "enabled".into(),
            bounds: Bounds::Boolean,
            when: vec![],
        },
        Parameter {
            name: "workers".into(),
            bounds: Bounds::Integer {
                min: 1,
                max: 5,
                step: 2,
            },
            when: vec![Condition {
                parameter: "enabled".into(),
                equals: Setting::Boolean(true),
            }],
        },
    ])
    .unwrap();
    let mut proposal = Settings::from([("enabled".into(), Setting::Boolean(false))]);
    assert!(domain.accepts_exact(&proposal));
    proposal.insert("workers".into(), Setting::Integer(3));
    assert_eq!(domain.project(&proposal).unwrap().len(), 1);
    assert!(!domain.accepts_exact(&proposal));
    proposal.insert("enabled".into(), Setting::Boolean(true));
    assert!(domain.accepts_exact(&proposal));
    for invalid in [
        Setting::Integer(2),
        Setting::Integer(7),
        Setting::Boolean(true),
    ] {
        proposal.insert("workers".into(), invalid);
        assert!(!domain.accepts_exact(&proposal));
    }
    proposal.remove("workers");
    assert!(!domain.accepts_exact(&proposal));
    proposal.insert("workers".into(), Setting::Integer(1));
    proposal.insert("command".into(), Setting::Choice("run".into()));
    assert!(!domain.accepts_exact(&proposal));
}
