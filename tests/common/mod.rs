// Define a policy text shared by the tests - Purpose: One small synthetic policy that every test can reuse
pub const POLICY: &str = r#"{
 "policy_map_version": 1,
 "techniques": {"masking": {"reversible": false}, "tokenization": {"reversible": true}, "redaction": {"reversible": false}},
 "classes": {
  "direct_identifier": {"sensitive": true, "approved_techniques": ["tokenization", "redaction"], "reversal_allowed_zones": ["restricted_zone"]},
  "secret_class": {"sensitive": true, "approved_techniques": [], "reversal_allowed_zones": []},
  "public": {"sensitive": false}
 },
 "default_zone": "training_zone",
 "columns": {
  "users.identifier": {"class": "public"},
  "users.email": {"class": "direct_identifier", "technique": "tokenization", "zone": "restricted_zone"},
  "users.full_name": {"class": "direct_identifier", "technique": "redaction"}
 }
}"#;
