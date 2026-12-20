//! The PHC string an Argon2id hash is stored as, `$argon2id$v=19$m=47104,t=1,p=1$<salt>$<hash>`, written and read
//! by hand: salt and hash in standard base64 without padding, nothing else accepted.

const PREFIX: &str = "$argon2id$v=19$";
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
/// A stored string names its own costs, so these bound what a row someone wrote may ask of a check.
const MOST_MEMORY_KIB: u32 = 128 * 1024;
const MOST_PASSES: u32 = 8;
const MOST_LANES: u32 = 16;
const SALT_BYTES: std::ops::RangeInclusive<usize> = 8..=64;
const TAG_BYTES: std::ops::RangeInclusive<usize> = 16..=64;
const MOST_COST_DIGITS: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Costs {
    pub memory_kib: u32,
    pub passes: u32,
    pub lanes: u32,
}

/// What every hash is made with: the contract's OWASP choice.
pub const CONTRACT: Costs = Costs {
    memory_kib: 47104,
    passes: 1,
    lanes: 1,
};
pub const CONTRACT_SALT_BYTES: usize = 16;
pub const CONTRACT_TAG_BYTES: usize = 32;

#[derive(Debug, PartialEq, Eq)]
pub struct Parsed {
    pub costs: Costs,
    pub salt: Vec<u8>,
    pub tag: Vec<u8>,
}

pub fn encode(costs: Costs, salt: &[u8], tag: &[u8]) -> String {
    format!(
        "{PREFIX}m={},t={},p={}${}${}",
        costs.memory_kib,
        costs.passes,
        costs.lanes,
        base64(salt),
        base64(tag)
    )
}

/// `None` for anything but an Argon2id version 19 string within the bounds.
pub fn parse(stored: &str) -> Option<Parsed> {
    let rest = stored.strip_prefix(PREFIX)?;
    let mut fields = rest.split('$');
    let (costs, salt, tag) = (fields.next()?, fields.next()?, fields.next()?);

    if fields.next().is_some() {
        return None;
    }

    let mut parts = costs.split(',');
    let memory_kib = cost(parts.next()?, "m=")?;
    let passes = cost(parts.next()?, "t=")?;
    let lanes = cost(parts.next()?, "p=")?;

    if parts.next().is_some() {
        return None;
    }

    let salt = unbase64(salt)?;
    let tag = unbase64(tag)?;
    let is_within_bounds = (1..=MOST_LANES).contains(&lanes)
        && memory_kib >= 8 * lanes
        && memory_kib <= MOST_MEMORY_KIB
        && (1..=MOST_PASSES).contains(&passes)
        && SALT_BYTES.contains(&salt.len())
        && TAG_BYTES.contains(&tag.len());

    is_within_bounds.then_some(Parsed {
        costs: Costs {
            memory_kib,
            passes,
            lanes,
        },
        salt,
        tag,
    })
}

fn cost(field: &str, prefix: &str) -> Option<u32> {
    let digits = field.strip_prefix(prefix)?;
    let is_plain = !digits.is_empty()
        && digits.len() <= MOST_COST_DIGITS
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && (digits == "0" || !digits.starts_with('0'));

    if !is_plain {
        return None;
    }

    digits.parse().ok()
}

/// Standard alphabet, no padding.
pub fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);

    for chunk in bytes.chunks(3) {
        let group = chunk
            .iter()
            .enumerate()
            .fold(0u32, |acc, (at, byte)| acc | u32::from(*byte) << (16 - 8 * at));

        for at in 0..=chunk.len() {
            out.push(char::from(ALPHABET[(group >> (18 - 6 * at) & 63) as usize]));
        }
    }

    out
}

/// Strict: no padding, no other alphabet, and no stray bits in the last symbol, so one hash has one spelling.
pub fn unbase64(text: &str) -> Option<Vec<u8>> {
    if text.len() % 4 == 1 {
        return None;
    }

    let mut out = Vec::with_capacity(text.len() / 4 * 3 + 2);

    for chunk in text.as_bytes().chunks(4) {
        let mut group = 0u32;

        for (at, symbol) in chunk.iter().enumerate() {
            let value = ALPHABET.iter().position(|candidate| candidate == symbol)?;
            group |= (value as u32) << (18 - 6 * at);
        }

        let bytes = chunk.len() * 6 / 8;
        let is_clean = group & ((1 << (24 - 8 * bytes)) - 1) == 0;

        if !is_clean {
            return None;
        }

        out.extend((0..bytes).map(|at| (group >> (16 - 8 * at)) as u8));
    }

    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_rfc_vectors_without_padding() {
        for (plain, coded) in [
            ("", ""),
            ("f", "Zg"),
            ("fo", "Zm8"),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg"),
            ("fooba", "Zm9vYmE"),
        ] {
            assert_eq!(base64(plain.as_bytes()), coded);
            assert_eq!(unbase64(coded).as_deref(), Some(plain.as_bytes()));
        }
        assert_eq!(base64(&[0xfb, 0xff]), "+/8");
    }

    #[test]
    fn base64_refuses_padding_other_alphabets_and_stray_bits() {
        for bad in ["Zg==", "Z", "Zh", "Zm9v-", "Zm 9", "Zm9vY"] {
            assert_eq!(unbase64(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_hash_round_trips_and_is_97_characters_at_the_contract_costs() {
        let stored = encode(CONTRACT, &[7; 16], &[9; 32]);
        let parsed = parse(&stored).expect("parses");

        assert_eq!(stored.len(), 97);
        assert_eq!(parsed.costs, CONTRACT);
        assert_eq!((parsed.salt, parsed.tag), (vec![7; 16], vec![9; 32]));
    }

    #[test]
    fn only_argon2id_version_19_within_the_bounds_is_read() {
        let salt = base64(&[1; 16]);
        let tag = base64(&[2; 32]);
        let with = |head: &str, costs: &str| format!("${head}${costs}${salt}${tag}");

        assert!(parse(&with("argon2id$v=19", "m=47104,t=1,p=1")).is_some());
        for bad in [
            with("argon2i$v=19", "m=47104,t=1,p=1"),
            with("argon2id$v=16", "m=47104,t=1,p=1"),
            with("argon2id$v=19", "m=47104,t=1"),
            with("argon2id$v=19", "m=047104,t=1,p=1"),
            with("argon2id$v=19", "m=47104,t=1,p=1,x=2"),
            with("argon2id$v=19", "t=1,m=47104,p=1"),
            with("argon2id$v=19", "m=999999999,t=1,p=1"),
            with("argon2id$v=19", "m=47104,t=0,p=1"),
            with("argon2id$v=19", "m=47104,t=99,p=1"),
            with("argon2id$v=19", "m=47104,t=1,p=0"),
            with("argon2id$v=19", "m=4,t=1,p=1"),
            with("argon2id$v=19", "m=+1,t=1,p=1"),
            format!("{}$extra", with("argon2id$v=19", "m=47104,t=1,p=1")),
            "$2y$12$abcdefghijklmnopqrstuuABCDEFGHIJKLMNOPQRSTUVWXYZ01234".to_owned(),
            String::new(),
        ] {
            assert_eq!(parse(&bad), None, "{bad}");
        }
        assert_eq!(
            parse(&format!("$argon2id$v=19$m=47104,t=1,p=1${}${tag}", base64(&[1; 7]))),
            None
        );
    }
}
