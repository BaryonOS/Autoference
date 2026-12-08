//! Bounded generated headless office/browser/development proxy work units.
//! No application observation, user inputs, clocks, processes, I/O or admission.
use super::{mix, Workload};

/// Logical per-worker scratch reservation for fixed-size proxy arrays; not a
/// measurement of stack/allocator/process overhead or a physical admission.
pub const DECLARED_SCRATCH_PER_WORKER: u64 = 512;

const ROWS: usize = 4;
const COLS: usize = 4;
const WIDTH: u16 = 32;
const RUNS: usize = 16;
const EXPRESSIONS: usize = 8;

fn sample(seed: u64, ordinal: usize) -> u64 {
    mix(seed.wrapping_add(ordinal as u64))
}

#[derive(Clone, Copy)]
struct BoxSize {
    width: u16,
    height: u16,
}

/// Generate four exactly filled rows, with variable word/box sizes. A greedy
/// layout must independently recover the intended rows; no real text or DOM.
fn layout_input(seed: u64, browser: bool) -> [BoxSize; ROWS * COLS] {
    let mut boxes = [BoxSize { width: 0, height: 0 }; ROWS * COLS];
    for row in 0..ROWS {
        let mut occupied = 0;
        for col in 0..COLS {
            let i = row * COLS + col;
            let width = if col + 1 == COLS {
                WIDTH - occupied - (COLS as u16 - 1)
            } else {
                1 + (sample(seed, i) % 6) as u16
            };
            let height = if browser { 1 + (sample(seed, 32 + i) % 8) as u16 } else { 1 };
            boxes[i] = BoxSize { width, height };
            occupied += width;
        }
    }
    boxes
}

fn placed(checksum: u64, index: usize, x: u16, y: u16, b: BoxSize) -> u64 {
    let packed = (u64::from(x) << 48) | (u64::from(y) << 32)
        | (u64::from(b.width) << 16) | u64::from(b.height);
    mix(checksum ^ packed ^ index as u64)
}

fn expected_layout(boxes: &[BoxSize; ROWS * COLS]) -> u64 {
    let mut checksum = 0;
    let mut y = 0;
    for (row, group) in boxes.chunks_exact(COLS).enumerate() {
        let mut x = 0;
        let mut height = 0;
        for (col, &b) in group.iter().enumerate() {
            checksum = placed(checksum, row * COLS + col, x, y, b);
            x += b.width + 1;
            height = height.max(b.height);
        }
        y += height + 1;
    }
    mix(checksum ^ u64::from(y - 1) ^ ((ROWS as u64) << 32))
}

fn greedy_layout(boxes: &[BoxSize; ROWS * COLS]) -> u64 {
    let mut checksum = 0;
    let (mut x, mut y, mut height, mut rows) = (0_u16, 0_u16, 0_u16, 1_u64);
    for (index, &b) in boxes.iter().enumerate() {
        if x > 0 && x + 1 + b.width > WIDTH {
            y += height + 1;
            x = 0;
            height = 0;
            rows += 1;
        }
        if x > 0 {
            x += 1;
        }
        checksum = placed(checksum, index, x, y, b);
        x += b.width;
        height = height.max(b.height);
    }
    mix(checksum ^ u64::from(y + height) ^ (rows << 32))
}

#[derive(Clone, Copy)]
struct Run {
    len: usize,
    value: u8,
}

fn image_input(seed: u64) -> [Run; RUNS] {
    std::array::from_fn(|i| Run {
        len: 1 + (sample(seed, i) % 4) as usize,
        value: (sample(seed, RUNS + i) & 255) as u8,
    })
}

/// Expected weighted sum computed without expanding the generated RLE pixels.
fn expected_image(runs: &[Run; RUNS]) -> u64 {
    let (mut count, mut sum) = (0_u64, 0_u64);
    for run in runs {
        let len = run.len as u64;
        let weights = len * (2 * count + len + 1) / 2;
        sum += weights * u64::from(run.value);
        count += len;
    }
    (count << 32) | sum
}

fn decode_image(runs: &[Run; RUNS]) -> u64 {
    let mut pixels = [0_u8; RUNS * 4];
    let mut count = 0;
    for run in runs {
        pixels[count..count + run.len].fill(run.value);
        count += run.len;
    }
    let sum: u64 = pixels[..count].iter().enumerate()
        .map(|(i, v)| (i as u64 + 1) * u64::from(*v)).sum();
    ((count as u64) << 32) | sum
}

#[derive(Clone, Copy)]
struct Expr {
    symbol: u8,
    add: u8,
    scale: u8,
}

fn program_input(seed: u64) -> ([u8; 4], [Expr; EXPRESSIONS]) {
    let symbols = std::array::from_fn(|i| (sample(seed, i) & 255) as u8);
    let exprs = std::array::from_fn(|i| Expr {
        symbol: (sample(seed, 4 + 3 * i) % 4) as u8,
        add: (sample(seed, 5 + 3 * i) % 16) as u8,
        scale: 1 + (sample(seed, 6 + 3 * i) % 8) as u8,
    });
    (symbols, exprs)
}

/// Independent algebraic reference, not a bytecode interpreter.
fn expected_program(symbols: &[u8; 4], exprs: &[Expr; EXPRESSIONS]) -> u64 {
    exprs.iter().enumerate().map(|(i, e)| {
        (i as u64 + 1) * (u64::from(symbols[e.symbol as usize]) + u64::from(e.add))
            * u64::from(e.scale)
    }).sum()
}

fn compile_link_program(symbols: &[u8; 4], exprs: &[Expr; EXPRESSIONS]) -> Option<u64> {
    const LOAD: u16 = 0x100;
    const ADD: u16 = 0x200;
    const MUL: u16 = 0x300;
    const EMIT: u16 = 0x400;

    // Compile fixed generated expressions into a tiny local instruction stream.
    let mut code = [0_u16; EXPRESSIONS * 4];
    for (i, e) in exprs.iter().enumerate() {
        let at = i * 4;
        code[at..at + 4].copy_from_slice(&[
            LOAD | u16::from(e.symbol), ADD | u16::from(e.add),
            MUL | u16::from(e.scale), EMIT,
        ]);
    }
    // Link each symbolic load to its generated table value, no real executable.
    for instruction in &mut code {
        if *instruction & 0xff00 == LOAD {
            let index = (*instruction & 0xff) as usize;
            *instruction = LOAD | u16::from(*symbols.get(index)?);
        }
    }
    let (mut value, mut output, mut count) = (0_u64, 0_u64, 0_u64);
    for instruction in code {
        let operand = u64::from(instruction & 0xff);
        match instruction & 0xff00 {
            LOAD => value = operand,
            ADD => value += operand,
            MUL => value *= operand,
            EMIT => {
                count += 1;
                output += count * value;
            }
            _ => return None,
        }
    }
    (count == EXPRESSIONS as u64).then_some(output)
}

/// Generate an expected result by construction/reference, never a metric.
pub(crate) fn expected_output(workload: Workload, seed: u64) -> Option<u64> {
    Some(match workload {
        Workload::OfficeLayout | Workload::BrowserLayout =>
            expected_layout(&layout_input(seed, workload == Workload::BrowserLayout)),
        Workload::BrowserImageDecode => expected_image(&image_input(seed)),
        Workload::DevelopmentCompileLink => {
            let (symbols, exprs) = program_input(seed);
            expected_program(&symbols, &exprs)
        }
        _ => return None,
    })
}

/// Pure, bounded single-unit proxy computation. It is not a timed benchmark,
/// runner, guard, admission grant or authority to launch any real application.
/// A future executor must independently admit and supervise the aggregate work.
pub fn proxy_output(workload: Workload, seed: u64) -> Option<u64> {
    Some(match workload {
        Workload::OfficeLayout | Workload::BrowserLayout =>
            greedy_layout(&layout_input(seed, workload == Workload::BrowserLayout)),
        Workload::BrowserImageDecode => decode_image(&image_input(seed)),
        Workload::DevelopmentCompileLink => {
            let (symbols, exprs) = program_input(seed);
            compile_link_program(&symbols, &exprs)?
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workload::{
        Arrival, DeclaredEnvironment, Envelope, Locality, Phase, PlanError,
        Scenario, ScenarioFamily, SCENARIO_VERSION,
    };

    const PROXIES: [Workload; 4] = [
        Workload::OfficeLayout, Workload::BrowserLayout,
        Workload::BrowserImageDecode, Workload::DevelopmentCompileLink,
    ];

    #[test]
    fn generated_work_matches_independent_reference() {
        // Independently calculated integer reference values for generator v1.
        let golden = [
            3734251034642501082_u64, 10568526701761949465,
            115964167053, 13211,
        ];
        for (workload, expected) in PROXIES.into_iter().zip(golden) {
            assert_eq!(proxy_output(workload, 0), Some(expected));
            for seed in [0, 1, 17, u64::MAX] {
                assert_eq!(proxy_output(workload, seed), expected_output(workload, seed));
                assert!(proxy_output(workload, seed).is_some());
            }
            assert_ne!(proxy_output(workload, 0), proxy_output(workload, 1));
        }
        assert_eq!(proxy_output(Workload::InferenceV6, 0), None);
    }

    #[test]
    fn layout_is_constructed_with_four_exact_rows_and_bounded_dimensions() {
        for browser in [false, true] {
            for seed in [0, 1, u64::MAX] {
                let boxes = layout_input(seed, browser);
                for row in boxes.chunks_exact(COLS) {
                    assert_eq!(row.iter().map(|b| b.width).sum::<u16>() + (COLS as u16 - 1), WIDTH);
                    assert!(row.iter().all(|b| b.width > 0 && (1..=8).contains(&b.height)));
                }
                assert_eq!(greedy_layout(&boxes), expected_layout(&boxes));
            }
        }
    }

    #[test]
    fn decoded_pixel_count_and_weighted_output_are_exact() {
        let runs = [Run { len: 4, value: 2 }; RUNS];
        let count = (RUNS * 4) as u64;
        let expected = (count << 32) | (count * (count + 1));
        assert_eq!(decode_image(&runs), expected);
        assert_eq!(expected_image(&runs), expected);
        let exprs = [Expr { symbol: 3, add: 2, scale: 4 }; EXPRESSIONS];
        let symbols = [1, 2, 3, 5];
        let expected = 28 * (EXPRESSIONS * (EXPRESSIONS + 1) / 2) as u64;
        assert_eq!(compile_link_program(&symbols, &exprs), Some(expected));
        assert_eq!(expected_program(&symbols, &exprs), expected);
    }

    fn plan(workload: Workload, family: ScenarioFamily) -> Scenario {
        Scenario {
            version: SCENARIO_VERSION, family, seed: 17, replicate: 0,
            environment: DeclaredEnvironment::SoftwareFixture,
            warmup_ms: 0, cooldown_ms: 0,
            phases: vec![Phase {
                workload, generator_version: 1, depends_on: vec![], start_ms: 0,
                duration_ms: 20, max_units: 4, workers: 2,
                working_set_bytes: DECLARED_SCRATCH_PER_WORKER * 2,
                locality: Locality::None, arrival: Arrival::FixedWork,
            }],
            envelope: Envelope {
                max_elapsed_ms: 20, max_workers: 2,
                max_working_set_bytes: DECLARED_SCRATCH_PER_WORKER * 2, max_work_units: 4,
            },
        }
    }

    #[test]
    fn registered_scenarios_bind_correctness_and_aggregate_budget() {
        for (workload, family) in [
            (Workload::OfficeLayout, ScenarioFamily::Office),
            (Workload::BrowserLayout, ScenarioFamily::Browser),
            (Workload::BrowserImageDecode, ScenarioFamily::Browser),
            (Workload::DevelopmentCompileLink, ScenarioFamily::Development),
        ] {
            let s = plan(workload, family);
            let validated = s.clone().validate().unwrap();
            let item = validated.item(0, 0).unwrap();
            assert!(item.matches_output(proxy_output(workload, item.operand).unwrap()));
            assert!(!item.matches_output(item.expected_output ^ 1));
            assert_eq!(validated.item(0, 4), Err(PlanError::Index));
            let mut too_small = s.clone();
            too_small.phases[0].working_set_bytes -= 1;
            assert_eq!(too_small.validate(), Err(PlanError::Budget));
            let mut too_many = s.clone();
            too_many.phases[0].workers = 3;
            assert_eq!(too_many.validate(), Err(PlanError::Budget));
            let mut wrong = s;
            wrong.family = ScenarioFamily::Inference;
            assert_eq!(wrong.validate(), Err(PlanError::Family));
        }
    }
}
