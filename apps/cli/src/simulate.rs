use dim::model::{Backoff, Relation};
use std::io::{self, Write};

pub fn duration_ms(value: &str) -> Option<u64> {
    let (number, unit) = value.split_at(value.find(|c: char| !c.is_ascii_digit())?);
    let scale = match unit {
        "ms" => 1,
        "s" => 1_000,
        "m" => 60_000,
        "h" => 3_600_000,
        "d" => 86_400_000,
        _ => return None,
    };
    number.parse::<u64>().ok()?.checked_mul(scale)
}

pub fn trace(rel: &Relation, outage_ms: u64, out: &mut impl Write) -> io::Result<()> {
    let runtime = rel.runtime.clone().unwrap_or_default();
    let retries = runtime.retry.unwrap_or(0);
    writeln!(
        out,
        "{}: {} -> {} | outage [0, {outage_ms}) ms",
        rel.id, rel.from, rel.to
    )?;
    if runtime.timeout_ms.is_none() {
        writeln!(out, "timeout unspecified: assume immediate failure during outage")?;
    }
    if runtime.retry.is_none() {
        writeln!(out, "retry unspecified: assume 0 retries")?;
    }
    if let Some(strategy) = runtime.backoff {
        writeln!(
            out,
            "{} backoff: base delay unspecified, assume 1000 ms",
            strategy.as_str()
        )?;
    } else if retries > 0 {
        writeln!(out, "backoff unspecified: assume immediate retries")?;
    }

    // A final timeout or backoff may carry the clock past u64::MAX.
    let mut now = 0u128;
    let mut retry = 0;
    loop {
        if retry == 0 {
            writeln!(out, "0 ms  initial attempt")?;
        } else {
            let delay = match runtime.backoff {
                None => 0,
                Some(Backoff::Fixed) => 1000,
                Some(Backoff::Linear) => 1000 * u128::from(retry),
                // With a u64 outage, the dependency recovers before shift 64.
                Some(Backoff::Exponential) => 1000u128 << (retry - 1),
            };
            writeln!(out, "{now} ms  backoff {delay} ms")?;
            now += delay;
            writeln!(out, "{now} ms  retry {retry}/{retries}")?;
        }
        let unit = if retry == 1 { "retry" } else { "retries" };
        if now >= u128::from(outage_ms) {
            return writeln!(out, "{now} ms  success after {retry} {unit}");
        }
        if let Some(timeout) = runtime.timeout_ms {
            now += u128::from(timeout);
            writeln!(out, "{now} ms  timeout")?;
        } else {
            writeln!(out, "{now} ms  unavailable")?;
        }
        if retry == retries {
            return writeln!(out, "{now} ms  failed: exhausted {retries} {unit}");
        }
        retry += 1;
        // Bound terminal output even for a u32::MAX retry budget. Find the
        // first healthy retry (or the last allowed one) by its start time.
        if retry == 1001 && retries > retry {
            let start = |index: u32| {
                let n = u128::from(index);
                let waits = match runtime.backoff {
                    None => 0,
                    Some(Backoff::Fixed) => 1000 * n,
                    Some(Backoff::Linear) => 500 * n * (n + 1),
                    Some(Backoff::Exponential) => unreachable!("already recovered before retry 65"),
                };
                waits + n * u128::from(runtime.timeout_ms.unwrap_or(0))
            };
            let mut last = retries;
            while retry < last {
                let mid = retry + (last - retry) / 2;
                if start(mid) < u128::from(outage_ms) {
                    retry = mid + 1;
                } else {
                    last = mid;
                }
            }
            if retry > 1001 {
                writeln!(out, "... omitted {} failed retries", retry - 1001)?;
                now = start(retry - 1) + u128::from(runtime.timeout_ms.unwrap_or(0));
            }
        }
    }
}
