//! Decode each object once. Deserializing directly into Value would silently
//! overwrite duplicate fields, including escaped spellings of the same key.
use anyhow::{Context, Result, ensure};
use serde::de::{self, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};
use std::{collections::BTreeSet, fmt};

pub(super) const MAX_BYTES: u64 = 16 * 1024;

struct Node<'a> {
    depth: u8,
    remaining: &'a mut usize,
}

impl Node<'_> {
    fn child(&mut self) -> Node<'_> {
        Node {
            depth: self.depth + 1,
            remaining: self.remaining,
        }
    }
}

impl<'de> DeserializeSeed<'de> for Node<'_> {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        if self.depth > 12 || *self.remaining == 0 {
            return Err(de::Error::custom("插件清单结构超出限制"));
        }
        *self.remaining -= 1;
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Node<'_> {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_map<M: MapAccess<'de>>(mut self, mut input: M) -> Result<Value, M::Error> {
        let mut fields = Map::new();
        while let Some(key) = input.next_key::<String>()? {
            if key.encode_utf16().count() > 128 || fields.contains_key(&key) {
                return Err(de::Error::custom("插件清单字段过长或重复"));
            }
            fields.insert(key, input.next_value_seed(self.child())?);
        }
        Ok(Value::Object(fields))
    }

    fn visit_seq<S: SeqAccess<'de>>(mut self, mut input: S) -> Result<Value, S::Error> {
        let mut items = Vec::new();
        while let Some(item) = input.next_element_seed(self.child())? {
            items.push(item);
        }
        Ok(Value::Array(items))
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
        Ok(value.into())
    }
    fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
        Ok(value.into())
    }
    fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
        Ok(value.into())
    }
    fn visit_f64<E>(self, value: f64) -> Result<Value, E> {
        Ok(value.into())
    }
    fn visit_str<E>(self, value: &str) -> Result<Value, E> {
        Ok(value.into())
    }
}

pub(super) fn parse(bytes: &[u8]) -> Result<Value> {
    let mut reader = serde_json::Deserializer::from_slice(bytes);
    let mut remaining = 2048;
    let manifest = Node {
        depth: 0,
        remaining: &mut remaining,
    }
    .deserialize(&mut reader)?;
    reader.end()?;
    ensure!(
        manifest["api"].as_u64() == Some(u64::from(crate::API)),
        "需要 MBX {}，请用新 SDK 重新打包",
        crate::API
    );
    validate_parameters(&manifest)?;
    Ok(manifest)
}

fn validate_parameters(manifest: &Value) -> Result<()> {
    let normalized = |value: &Value| value.as_f64().is_some_and(|v| (0.0..=1.0).contains(&v));
    ensure!(
        manifest["effect"].get("presetSlot").is_none(),
        "MBX 3 不支持 effect.presetSlot"
    );
    let mut ids = BTreeSet::new();
    if let Some(parameters) = manifest.get("parameters") {
        for parameter in parameters.as_array().context("插件参数列表无效")? {
            for field in ["slot", "source"] {
                ensure!(
                    parameter.get(field).is_none(),
                    "MBX 3 不支持 parameter.{field}"
                );
            }
            let id = parameter["id"].as_str().context("插件参数缺少标识")?;
            ensure!(!id.is_empty() && ids.insert(id), "插件参数标识为空或重复");
            ensure!(normalized(&parameter["default"]), "插件参数默认值无效");
        }
    }
    if let Some(presets) = manifest.get("presets") {
        for preset in presets.as_array().context("插件预设列表无效")? {
            let values = preset["values"]
                .as_object()
                .context("插件预设缺少命名参数")?;
            ensure!(
                !values.is_empty()
                    && values
                        .iter()
                        .all(|(key, value)| { ids.contains(key.as_str()) && normalized(value) }),
                "插件预设必须按已声明的参数标识提供 0 到 1 的数值"
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rejects_duplicate_keys_before_building_the_manifest() {
        for bytes in [
            br#"{"api":2,"api":3}"#.as_slice(),
            br#"{"api":3,"\u0061pi":3}"#,
            br#"{"api":3,"native":{"abi":3,"abi":2}}"#,
            br#"{"api":3,"parameters":[{"id":"a","id":"b","default":1}]}"#,
            br#"{"api":3,"presets":[{"values":{"gain":0,"gain":1}}]}"#,
        ] {
            let error = parse(bytes).unwrap_err();
            assert!(error.to_string().contains("重复"), "{error}");
        }
    }

    #[test]
    fn manifest_limits_and_json_types() -> Result<()> {
        let data = br#"{"api":3,"items":[false,null,"a",-2,0.125,18446744073709551615]}"#;
        let manifest = parse(data)?;
        assert_eq!(manifest, serde_json::from_slice::<Value>(data)?);
        assert!(parse(br#"{"api":3} {}"#).is_err());
        let deep = format!(
            r#"{{"api":3,"items":{}0{}}}"#,
            "[".repeat(12),
            "]".repeat(12)
        );
        assert!(parse(deep.as_bytes()).is_err());
        let large = json!({"api":3, "items":vec![0; 2046]});
        assert!(parse(&serde_json::to_vec(&large)?).is_err());
        let key = "a".repeat(129);
        assert!(parse(&serde_json::to_vec(&json!({"api":3, (key):0}))?).is_err());
        Ok(())
    }

    #[test]
    fn presets_use_declared_parameter_names_and_normalized_values() -> Result<()> {
        let manifest = json!({
            "effect": {"node": "echo"},
            "inputs": [{"source": "mid"}],
            "parameters": [{"id":"gain", "default":0.5}, {"id":"limiter", "default":1}],
            "presets": [{"values":{"gain":0.25}}]
        });
        validate_parameters(&manifest)?;
        for field in ["slot", "source"] {
            let mut invalid = manifest.clone();
            invalid["parameters"][0][field] = Value::Null;
            assert!(validate_parameters(&invalid).is_err());
        }
        let mut invalid = manifest.clone();
        invalid["effect"]["presetSlot"] = json!(0);
        assert!(validate_parameters(&invalid).is_err());
        for values in [
            json!({"other":0}),
            json!({"gain":true}),
            json!({"gain":1.1}),
            json!([0.25]),
            json!({}),
        ] {
            let mut invalid = manifest.clone();
            invalid["presets"][0]["values"] = values;
            assert!(validate_parameters(&invalid).is_err());
        }
        Ok(())
    }
}
