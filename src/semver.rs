use std::{cmp::Ordering, fmt, str::FromStr};

/// A stable MAJOR.MINOR.PATCH version. Suffixes are rejected.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ParseError;

impl FromStr for Version {
    type Err = ParseError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let mut parts = raw.split('.');
        let number = |value: Option<&str>| {
            let text = value.ok_or(ParseError)?;
            if text.is_empty()
                || (text.len() > 1 && text.starts_with('0'))
                || !text.bytes().all(|b| b.is_ascii_digit())
            {
                return Err(ParseError);
            }
            text.parse::<u64>().map_err(|_| ParseError)
        };
        let major = number(parts.next())?;
        let minor = number(parts.next())?;
        let patch = number(parts.next())?;
        if parts.next().is_some() {
            return Err(ParseError);
        }
        Ok(Self {
            major,
            minor,
            patch,
        })
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch))
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_versions_are_ordered_numerically() {
        assert!("1.9.99".parse::<Version>().unwrap() < "2.0.0".parse().unwrap());
        assert!("2.1.9".parse::<Version>().unwrap() < "2.2.0".parse().unwrap());
        assert_eq!("3.0.1".parse::<Version>().unwrap().to_string(), "3.0.1");
    }

    #[test]
    fn parser_accepts_only_stable_major_minor_patch() {
        for raw in [
            "",
            "1",
            "1.2",
            "01.2.3",
            "1.02.3",
            "1.2.03",
            "1.2.3.4",
            "1.2.3-x",
            "1.2.3+build.1",
            "18446744073709551616.0.0",
        ] {
            assert!(raw.parse::<Version>().is_err(), "{raw}");
        }
    }
}
