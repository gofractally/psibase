/// The same name and signature in both versions of this crate.
pub fn describe<T: core::fmt::Debug>(values: &[T]) -> String {
    format!("dup 1: {values:?}")
}
