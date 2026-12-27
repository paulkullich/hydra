/// Hydra's `either`. `Left` sorts before `Right`.
///
/// By Hydra convention `Left` carries the error, so the conversions map it to
/// `Result::Err`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Either<L, R> {
    Left(L),
    Right(R),
}

impl<L, R> From<Either<L, R>> for Result<R, L> {
    fn from(e: Either<L, R>) -> Self {
        match e {
            Either::Left(l) => Err(l),
            Either::Right(r) => Ok(r),
        }
    }
}

impl<L, R> From<Result<R, L>> for Either<L, R> {
    fn from(r: Result<R, L>) -> Self {
        match r {
            Ok(r) => Either::Right(r),
            Err(l) => Either::Left(l),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_to_and_from_result() {
        let ok: Result<i32, String> = Either::<String, i32>::Right(1).into();
        assert_eq!(ok, Ok(1));
        let back: Either<String, i32> = Err::<i32, String>("no".into()).into();
        assert_eq!(back, Either::Left("no".to_string()));
    }

    #[test]
    fn left_sorts_first() {
        assert!(Either::<i32, i32>::Left(9) < Either::Right(0));
    }
}
