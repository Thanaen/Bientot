use std::path::Path;

use super::application_support;

#[test]
fn the_data_folder_goes_in_the_library_of_the_home_folder() {
    assert_eq!(
        application_support(Path::new("/Users/ada")),
        Path::new("/Users/ada/Library/Application Support")
    );
}
