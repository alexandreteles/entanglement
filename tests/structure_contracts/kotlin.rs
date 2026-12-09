use super::*;

#[test]
fn kotlin_requirements_and_default_bodies_have_distinct_origins() {
    let result = analyze(
        "model.kt",
        "interface Base {\n fun required(): String\n fun provided(): String = \"base\"\n}\nclass Item : Base {\n override fun required(): String = \"item\"\n}\n",
    );
    let base = declaration(&result, "Base");
    assert_eq!(member(base, "required")["required"], true);
    assert_eq!(member(base, "provided")["required"], false);
    let item = declaration(&result, "Item");
    assert!(
        member(item, "required")["body"]
            .as_str()
            .unwrap()
            .contains("Item::required"),
        "{item:#}"
    );
    assert!(
        member(item, "provided")["body"]
            .as_str()
            .unwrap()
            .contains("Base::provided"),
        "{item:#}"
    );
}

#[test]
fn kotlin_conflicting_defaults_have_no_selected_body() {
    let result = analyze(
        "model.kt",
        "interface Left { fun shared(): Int = 1 }\ninterface Right { fun shared(): Int = 2 }\nclass Conflict : Left, Right {}\n",
    );
    let conflict = declaration(&result, "Conflict");
    assert!(
        !conflict["conflicts"].as_array().unwrap().is_empty(),
        "{conflict:#}"
    );
    assert!(
        conflict["members"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|member| member["name"] == "shared")
            .all(|member| member["body"].is_null())
    );
}

#[test]
fn kotlin_aliased_supertype_keeps_inherited_overloads_in_structural_selection() {
    let root = tempfile::tempdir().unwrap();
    write(
        &root.path().join("base.kt"),
        "package lib\nopen class Base {\n open fun work(value: Int): Int = value\n}\nopen class Middle : Base() {\n open fun work(value: String): String = value\n}\n",
    );
    write(
        &root.path().join("child.kt"),
        "package app\nimport lib.Middle as AliasedMiddle\nclass Child : AliasedMiddle()\n",
    );
    let result = report(&run("repo", root.path(), None, Some("structure")));
    let child = declaration(&result, "Child");
    let work_members: Vec<_> = child["members"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|member| member["name"] == "work")
        .collect();
    let has_middle = work_members.iter().any(|member| {
        member["body"]
            .as_str()
            .is_some_and(|body| body.contains("Middle::work"))
            || member["origin"]
                .as_str()
                .is_some_and(|origin| origin.contains("Middle::work"))
    });
    let has_base = work_members.iter().any(|member| {
        member["body"]
            .as_str()
            .is_some_and(|body| body.contains("Base::work"))
            || member["origin"]
                .as_str()
                .is_some_and(|origin| origin.contains("Base::work"))
    });
    assert!(
        has_middle && has_base,
        "Child should inherit both Middle::work and Base::work through aliased supertype: {child:#}"
    );
}
