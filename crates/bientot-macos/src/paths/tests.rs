use std::path::Path;

use super::{application_support, without_system_links};

#[test]
fn the_data_folder_goes_in_the_library_of_the_home_folder() {
    assert_eq!(
        application_support(Path::new("/Users/ada")),
        Path::new("/Users/ada/Library/Application Support")
    );
}

#[test]
fn the_links_of_macos_itself_are_spelled_as_their_folder_in_private() {
    for (path, real) in [
        ("/tmp/Bientot", "/private/tmp/Bientot"),
        (
            "/var/folders/xy/T/BientotDemo/0a",
            "/private/var/folders/xy/T/BientotDemo/0a",
        ),
        ("/etc/bientot", "/private/etc/bientot"),
        ("/tmp", "/private/tmp"),
    ] {
        assert_eq!(without_system_links(Path::new(path)), Path::new(real));
    }
}

#[test]
fn any_other_path_is_left_as_it_is() {
    for path in [
        "/private/tmp/Bientot",
        "/tmpfoo/Bientot",
        "/Users/ada/tmp/Bientot",
        "/Users/ada/Library/Application Support/Bientot",
        "tmp/Bientot",
        "/",
    ] {
        assert_eq!(without_system_links(Path::new(path)), Path::new(path));
    }
}
