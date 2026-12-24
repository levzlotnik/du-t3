//! Borrowed `zstruct` views with a lifetime parameter.

du_t3::setup!();

du_t3::program! {
    /// A borrowed byte slice with a label.
    zstruct SliceView<'a> {
        fn data(&self) -> &'a [u8];
        fn label(&self) -> &'static str;
        fn len(&self) -> usize {
            self.data().len()
        }
    }
}

/// Concrete borrowed byte storage.
pub struct Bytes<'a> {
    /// The borrowed bytes.
    pub bytes: &'a [u8],
    /// A borrowed label.
    pub label: &'a str,
}

impl<'a> SliceView::Interface<'a> for Bytes<'a> {
    fn data(&self) -> &'a [u8] {
        self.bytes
    }

    fn label(&self) -> &'static str {
        self.label
    }
}

/// Build a borrowed [`SliceView`] witness.
pub fn make_view<'a>(bytes: &'a [u8], label: &'a str) -> SliceView::Data<'a, Bytes<'a>> {
    SliceView::Data::new(Bytes { bytes, label })
}

/// Read the byte length through the `Value` judgement.
pub fn view_len<'a>(view: &SliceView::Data<'a, Bytes<'a>>) -> usize {
    use SliceView::Value as _;
    view.len()
}

/// Read the borrowed label through the `Value` judgement.
pub fn view_label<'a>(view: &SliceView::Data<'a, Bytes<'a>>) -> &'a str {
    use SliceView::Value as _;
    view.label()
}