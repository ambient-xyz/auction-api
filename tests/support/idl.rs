use serde_json::Value;

pub(super) fn idls() -> (Value, Value) {
    (
        serde_json::from_str(include_str!("../../idl/ambient_auction_v2.json")).unwrap(),
        serde_json::from_str(include_str!("../../codama/ambient_auction_v2.json")).unwrap(),
    )
}

fn definition<'a>(idl: &'a Value, name: &str) -> &'a Value {
    idl["types"]
        .as_array()
        .unwrap()
        .iter()
        .chain(idl["accounts"].as_array().unwrap())
        .find(|definition| definition["name"] == name)
        .unwrap_or_else(|| panic!("missing IDL definition {name}"))
}

fn type_size(idl: &Value, ty: &Value) -> usize {
    if let Some(primitive) = ty.as_str() {
        return match primitive {
            "u8" => 1,
            "u16" => 2,
            "u32" => 4,
            "u64" => 8,
            "publicKey" => 32,
            other => panic!("unsupported IDL primitive {other}"),
        };
    }
    if let Some(array) = ty.get("array") {
        return type_size(idl, &array[0]) * array[1].as_u64().unwrap() as usize;
    }
    if let Some(name) = ty.get("defined").and_then(Value::as_str) {
        return definition_size(idl, name);
    }
    panic!("unsupported IDL type {ty}");
}

pub fn definition_size(idl: &Value, name: &str) -> usize {
    definition(idl, name)["type"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|field| type_size(idl, &field["type"]))
        .sum()
}

pub fn field_offset(idl: &Value, type_name: &str, field_name: &str) -> usize {
    let fields = definition(idl, type_name)["type"]["fields"]
        .as_array()
        .unwrap();
    // Rust fields are snake_case and Shank fields are camelCase.
    let name = field_name.replace('_', "");
    let mut offset = 0;
    for field in fields {
        if field["name"].as_str().unwrap().eq_ignore_ascii_case(&name) {
            return offset;
        }
        offset += type_size(idl, &field["type"]);
    }
    panic!("missing field {type_name}.{field_name}");
}
