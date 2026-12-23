use bientot_platform::system::SystemDescription;

use super::describe;

#[test]
fn names_macos_and_its_version_and_no_desktop_or_session() {
    assert_eq!(
        describe([15, 7, 2]),
        SystemDescription {
            distribution: "macos".to_owned(),
            distribution_version: Some("15.7.2".to_owned()),
            desktops: Vec::new(),
            session_type: None,
        }
    );
}
