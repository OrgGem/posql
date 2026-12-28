//! One TDS 7.4 sp_executesql request, after ALL_HEADERS.

mod declaration;
mod scalar;
use declaration::{Profile, declarations};
use posql_core::{BindValue, Kind};

pub type Rpc<T = Option<i32>> = (String, Vec<(String, T)>);
type Result<T> = std::result::Result<T, &'static str>;

const MAX_BODY: usize = 128 * 1024;
const MAX_PARAMETERS: usize = 64;
const UNKNOWN_PLP_SIZE: u64 = u64::MAX - 1;
const NVARCHAR: u8 = 0xe7;
const INTN: u8 = 0x26;
const INT4: u8 = 0x38;

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, size: usize) -> Result<&'a [u8]> {
        let (bytes, rest) = self.0.split_at_checked(size).ok_or("Truncated RPC")?;
        self.0 = rest;
        Ok(bytes)
    }

    fn fixed<const N: usize>(&mut self) -> Result<[u8; N]> {
        self.take(N)?.try_into().map_err(|_| "Invalid RPC length")
    }

    fn byte(&mut self) -> Result<u8> {
        Ok(self.fixed::<1>()?[0])
    }

    fn word(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.fixed()?))
    }

    fn parameter_name(&mut self) -> Result<String> {
        let units = self.byte()?;
        if units > 128 {
            return Err("Invalid RPC parameter name length");
        }
        let name = utf16(self.take(usize::from(units) * 2)?)?;
        if self.byte()? != 0 {
            return Err("Only input RPC parameters are supported");
        }
        Ok(name)
    }

    fn text(&mut self) -> Result<String> {
        if self.byte()? != NVARCHAR {
            return Err("Expected nvarchar argument");
        }
        let max = self.word()?;
        self.take(5)?; // COLLATION. SQL and declarations are UTF-16LE.
        if max == u16::MAX {
            return self.plp_text();
        }
        let size = self.word()?;
        if max > 8000 || size > max {
            return Err("Invalid nvarchar size");
        }
        utf16(self.take(usize::from(size))?)
    }

    fn plp_text(&mut self) -> Result<String> {
        // Chunks can split a UTF-16 code unit. Never reserve from a wire length.
        let total = u64::from_le_bytes(self.fixed()?);
        let mut data = Vec::new();
        loop {
            let length = u32::from_le_bytes(self.fixed()?);
            if length == 0 {
                break;
            }
            data.extend_from_slice(self.take(length as usize)?);
        }
        if total != UNKNOWN_PLP_SIZE && total != data.len() as u64 {
            return Err("Invalid PLP length or NULL text");
        }
        utf16(&data)
    }

    fn integer(&mut self) -> Result<Option<i32>> {
        match self.byte()? {
            INT4 => (),
            INTN if self.byte()? == 4 => match self.byte()? {
                0 => return Ok(None),
                4 => (),
                _ => return Err("Invalid int length"),
            },
            _ => return Err("Expected int argument"),
        }
        Ok(Some(i32::from_le_bytes(self.fixed()?)))
    }
}

fn utf16(bytes: &[u8]) -> Result<String> {
    let (words, remainder) = bytes.as_chunks::<2>();
    if !remainder.is_empty() {
        return Err("Odd UTF-16 byte count");
    }
    char::decode_utf16(words.iter().copied().map(u16::from_le_bytes))
        .collect::<std::result::Result<String, _>>()
        .map_err(|_| "Invalid UTF-16")
}

fn standard_name(name: &str, expected: &str) -> bool {
    // SqlClient sends positional arguments. mssql-rust names them without '@'.
    name.is_empty()
        || name
            .strip_prefix('@')
            .unwrap_or(name)
            .eq_ignore_ascii_case(expected)
}

pub fn decode(body: &[u8]) -> Result<Rpc> {
    decode_rpc(body, Profile::Legacy, |input, _| input.integer())
}

pub fn decode_catalog(body: &[u8]) -> Result<Rpc> {
    decode_rpc(body, Profile::Catalog1, |input, _| input.integer())
}

pub fn decode_catalog_typed(body: &[u8]) -> Result<Rpc<BindValue>> {
    decode_rpc(body, Profile::Catalog2, |input, ty| input.data(ty))
}

pub fn decode_catalog_v3(body: &[u8]) -> Result<Rpc<BindValue>> {
    decode_rpc(body, Profile::Catalog3, |input, ty| input.data(ty))
}

fn decode_rpc<T>(
    body: &[u8],
    profile: Profile,
    read: impl Fn(&mut Reader<'_>, Kind) -> Result<T>,
) -> Result<Rpc<T>> {
    if body.len() > MAX_BODY {
        return Err("RPC exceeds size limit");
    }
    let mut input = Reader(body);
    let supported = match input.word()? {
        u16::MAX => input.word()? == 10, // ProcID for sp_executesql
        units @ 1..=128 => {
            let proc = utf16(input.take(usize::from(units) * 2)?)?;
            proc.eq_ignore_ascii_case("sp_executesql")
                || proc.eq_ignore_ascii_case("sys.sp_executesql")
        }
        _ => false,
    };
    let opts = input.word()?;
    // SqlClient 6.1.8 sets RPC_NOMETADATA on sp_executesql. We have
    // no cached schema, so always return fresh metadata for these results.
    const RPC_NOMETADATA: u16 = 2;
    if !supported || !matches!(opts, 0 | RPC_NOMETADATA) {
        return Err("Unsupported RPC procedure or options");
    }

    let name = input.parameter_name()?;
    let tedious = profile != Profile::Legacy && name.eq_ignore_ascii_case("@statement");
    if !tedious && !standard_name(&name, "stmt") {
        return Err("Unexpected sp_executesql argument");
    }
    let sql = input.text()?;
    // Tedious omits @params entirely for execSql without data parameters.
    // The compiler still rejects any undeclared variable in the SQL.
    if tedious && input.0.is_empty() {
        #[cfg(feature = "catalog-lab")]
        if orm_observed(profile) {
            trace_declaration(opts == RPC_NOMETADATA, true);
        }
        return Ok((sql, Vec::new()));
    }
    let name = input.parameter_name()?;
    let params_name = if tedious {
        name.eq_ignore_ascii_case("@params")
    } else {
        standard_name(&name, "params")
    };
    if !params_name {
        return Err("Unexpected sp_executesql argument");
    }
    let decl = input.text()?;
    let mut pending = declarations(&decl, profile)?;
    // Preserve the original order solely for the sequential ORM lab.
    // The wire may legitimately reorder named arguments.
    #[cfg(feature = "catalog-lab")]
    let original = orm_observed(profile).then(|| pending.clone());
    let mut parameters = Vec::with_capacity(pending.len());
    while !pending.is_empty() {
        let name = input.parameter_name()?;
        let index = pending
            .iter()
            .position(|(n, _)| n.eq_ignore_ascii_case(&name))
            .ok_or("RPC parameter does not match declaration")?;
        let (_, ty) = pending.swap_remove(index);
        #[cfg(feature = "catalog-lab")]
        let before = input.0;
        let value = read(&mut input, ty)?;
        #[cfg(feature = "catalog-lab")]
        if profile == Profile::Catalog3 {
            trace_type(parameters.len() + 1, ty, before, opts == RPC_NOMETADATA);
        }
        parameters.push((name, value));
    }
    if !input.0.is_empty() {
        return Err("Unexpected arguments or multiple RPC requests");
    }
    #[cfg(feature = "catalog-lab")]
    if let Some(original) = original {
        // Each declaration type was checked by the decoder above. The server
        // compares the resulting typed bindings with the client fixture.
        let ordered = original
            .iter()
            .map(|(name, _)| *name)
            .eq(parameters.iter().map(|(name, _)| name.as_str()));
        trace_declaration(opts == RPC_NOMETADATA, ordered);
    }
    Ok((sql, parameters))
}

#[cfg(feature = "catalog-lab")]
fn orm_observed(profile: Profile) -> bool {
    static ENABLED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        std::env::var("POSQL_PROFILE").as_deref() == Ok("1")
            && std::env::var_os("POSQL_LAB_ORM").is_some()
    });
    profile == Profile::Catalog3 && *ENABLED
}

#[cfg(feature = "catalog-lab")]
fn trace_declaration(no_metadata: bool, ordered: bool) {
    posql_core::emit_event(format_args!(
        "profile=rpc_decl nometadata={no_metadata} ordered={ordered}"
    ));
}

/// Synthetic lab only. Emit the verified type, never SQL, names, values,
/// collation bytes or lengths of actual payloads. Called only after decoding.
#[cfg(feature = "catalog-lab")]
fn trace_type(slot: usize, kind: Kind, wire: &[u8], no_metadata: bool) {
    static PROFILE: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("POSQL_PROFILE").as_deref() == Ok("1"));
    if !*PROFILE {
        return;
    }
    // Keep the established TYPE_INFO event unchanged for prior observers.
    if slot == 1 {
        posql_core::emit_event(format_args!("profile=rpc_options nometadata={no_metadata}"));
    }
    let token = wire[0];
    let max_bytes = match token {
        NVARCHAR | 0xa5 => u16::from_le_bytes([wire[1], wire[2]]),
        0x26 | 0x68 | 0x6d | 0x24 | 0x6a | 0x6c => u16::from(wire[1]),
        0x28 => 3,
        0x2a => u16::from(crate::scalar::time_bytes(wire[1])) + 3,
        _ => crate::scalar::fixed(kind).map_or(0, |f| u16::from(f.width)),
    };
    posql_core::emit_event(format_args!(
        "profile=rpc_type ordinal={slot} kind={kind:?} token=0x{token:02x} max_bytes={max_bytes}"
    ));
}

#[cfg(test)]
mod tests {
    mod v3;
    use super::*;

    const PROC: [u8; 6] = [0xff, 0xff, 10, 0, 0, 0];
    const SQL: &str = "SELECT @id AS [Mã]";

    fn unicode(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    fn text(out: &mut Vec<u8>, s: &str, plp: Option<u64>) {
        named_text(out, "", s, plp);
    }

    fn named_text(out: &mut Vec<u8>, name: &str, s: &str, plp: Option<u64>) {
        let data = unicode(s);
        argument(out, name, &[NVARCHAR]);
        out.extend(if plp.is_some() { u16::MAX } else { 8000 }.to_le_bytes());
        out.extend([0; 5]);
        if let Some(total) = plp {
            out.extend(total.to_le_bytes());
            for chunk in data.chunks(5) {
                out.extend((chunk.len() as u32).to_le_bytes());
                out.extend(chunk);
            }
            out.extend(0_u32.to_le_bytes());
        } else {
            out.extend((data.len() as u16).to_le_bytes());
            out.extend(data);
        }
    }

    fn header(declaration: &str) -> Vec<u8> {
        let mut out = PROC.to_vec();
        text(&mut out, SQL, None);
        text(&mut out, declaration, None);
        out
    }

    fn argument(out: &mut Vec<u8>, name: &str, data: &[u8]) {
        out.push(name.len() as u8);
        out.extend(unicode(name));
        out.push(0);
        out.extend(data);
    }

    fn nvarchar(out: &mut Vec<u8>, max: u16, bytes: Option<&[u8]>) {
        argument(out, "@ID", &[NVARCHAR]);
        out.extend(max.to_le_bytes());
        out.extend([0; 5]);
        out.extend(bytes.map_or(u16::MAX, |v| v.len() as u16).to_le_bytes());
        out.extend(bytes.unwrap_or_default());
    }

    #[test]
    fn typed_rpc_preserves_declared_width_null_empty_and_supplementary_characters() {
        for (units, max, value) in [
            (1, 2, None),
            (1, 2, Some(String::new())),
            (1, 2, Some("Đ".to_owned())),
            (50, 100, Some("📚".repeat(25))),
            (4000, 8000, Some("📚".repeat(2000))),
        ] {
            let mut request = header(&format!("@id NVarChar({units})"));
            nvarchar(&mut request, max, value.as_deref().map(unicode).as_deref());
            assert!(decode_catalog(&request).is_err());
            assert!(decode(&request).is_err());
            assert_eq!(
                decode_catalog_typed(&request).unwrap(),
                (
                    SQL.into(),
                    vec![("@ID".into(), BindValue::NVarChar { units, value })]
                )
            );
        }
    }

    #[test]
    fn tedious_rpc_resolves_mixed_arguments_by_name_and_preserves_repeat_reference() {
        let mut request = PROC.to_vec();
        let sql = "SELECT @id, @a, @id";
        named_text(&mut request, "@statement", sql, Some(UNKNOWN_PLP_SIZE));
        named_text(&mut request, "@params", "@a INT, @id nvarchar(50)", None);
        nvarchar(&mut request, 100, Some(&unicode("Một")));
        argument(&mut request, "@a", &[INTN, 4, 0]);
        assert_eq!(
            decode_catalog_typed(&request).unwrap(),
            (
                sql.into(),
                vec![
                    (
                        "@ID".into(),
                        BindValue::NVarChar {
                            units: 50,
                            value: Some("Một".into())
                        }
                    ),
                    ("@a".into(), BindValue::Int(None))
                ]
            )
        );
        for n in 0..request.len() {
            // A complete @statement by itself is Tedious' zero-bind form.
            if let Ok((_, parameters)) = decode_catalog_typed(&request[..n]) {
                assert!(parameters.is_empty());
            }
        }
        argument(&mut request, "@a", &[INTN, 4, 0]);
        assert!(decode_catalog_typed(&request).is_err());
    }

    #[test]
    fn invalid_typed_data_is_rejected_before_compilation() {
        for (max, value) in [
            (0, vec![]),
            (1, vec![]),
            (3, unicode("a")),
            (8002, vec![]),
            (2, unicode("ab")),
            (8000, unicode("📚")),
            (2, vec![0]),
            (2, vec![0, 0xd8]),
            (2, vec![0, 0xdc]),
            (2, vec![0, 0]),
        ] {
            let mut request = header("@id nvarchar(1)");
            nvarchar(&mut request, max, Some(&value));
            assert!(decode_catalog_typed(&request).is_err());
        }
        for ty in [
            "nvarchar(0)",
            "nvarchar(4001)",
            "nvarchar(max)",
            "nvarchar(+1)",
            "nvarchar(1) OUTPUT",
            "varchar(1)",
            "int",
            "nvarchar(1), @ID int",
        ] {
            let mut request = header(&format!("@id {ty}"));
            nvarchar(&mut request, 2, None);
            assert!(decode_catalog_typed(&request).is_err(), "{ty}");
        }
        let mut request = header("@id nvarchar(1)");
        named_text(&mut request, "@id", "a", Some(2));
        assert!(decode_catalog_typed(&request).is_err());
        let mut wrong = header("@id nvarchar(1)");
        argument(&mut wrong, "@id", &[INTN, 4, 0]);
        assert!(decode_catalog_typed(&wrong).is_err());
        let declaration = (0..33)
            .map(|i| format!("@p{i} int"))
            .collect::<Vec<_>>()
            .join(",");
        let mut excess = header(&declaration);
        for i in 0..33 {
            argument(&mut excess, &format!("@p{i}"), &[INTN, 4, 0]);
        }
        assert!(decode_catalog_typed(&excess).is_err());
        assert!(decode_catalog(&excess).is_ok());
    }

    #[test]
    fn catalog_keeps_standard_rpc_and_limits_the_alternate_envelope() {
        let mut standard = header("@id int");
        argument(&mut standard, "@id", &[INTN, 4, 0]);
        assert_eq!(decode_catalog(&standard), decode(&standard));

        let mut no_binds = PROC.to_vec();
        named_text(&mut no_binds, "@statement", "SELECT 1", None);
        assert_eq!(
            decode_catalog(&no_binds).unwrap(),
            ("SELECT 1".into(), vec![])
        );
        assert!(decode(&no_binds).is_err());
        no_binds.push(0);
        assert!(decode_catalog(&no_binds).is_err());

        let rpc = |stmt, decl| {
            let mut out = PROC.to_vec();
            named_text(&mut out, stmt, SQL, Some(UNKNOWN_PLP_SIZE));
            named_text(&mut out, decl, "@id int", None);
            argument(&mut out, "@id", &[INTN, 4, 0]);
            out
        };
        assert_eq!(
            decode_catalog(&rpc("@statement", "@params")).unwrap(),
            (SQL.into(), vec![("@id".into(), None)])
        );
        for (stmt, decl) in [
            ("@statement", ""),
            ("@statement", "params"),
            ("@@statement", "@params"),
            ("statement", "@params"),
            ("@params", "@statement"),
            ("@statement", "@stmt"),
        ] {
            assert!(decode_catalog(&rpc(stmt, decl)).is_err());
        }
    }

    #[test]
    fn optional_at_is_limited_to_sp_executesql_control_names() {
        let request = |stmt: &str, params: &str, bind: &str| {
            let mut out = PROC.to_vec();
            named_text(&mut out, stmt, "SELECT @P1", None);
            named_text(&mut out, params, "@P1 int", None);
            argument(&mut out, bind, &[INTN, 4, 4, 1, 0, 0, 0]);
            out
        };
        for (stmt, params) in [("stmt", "params"), ("@STMT", "@Params"), ("", "")] {
            let (_, args) = decode(&request(stmt, params, "@P1")).unwrap();
            assert_eq!(args, [("@P1".into(), Some(1))]);
        }
        for (stmt, params) in [
            ("@", "params"),
            ("@@stmt", "params"),
            ("stmt", "@@params"),
            ("params", "stmt"),
            ("stmt", "other"),
        ] {
            assert!(decode(&request(stmt, params, "@P1")).is_err());
        }
        assert!(decode(&request("stmt", "params", "P1")).is_err());
    }

    #[test]
    fn sqlclient_int_and_null_binds_are_matched_by_name() {
        let mut request = header("@id int, @tag INT");
        argument(&mut request, "@tag", &[INTN, 4, 0]);
        argument(&mut request, "@id", &[INTN, 4, 4, 255, 255, 255, 255]);
        let (sql, args) = decode(&request).unwrap();
        assert_eq!(sql, SQL);
        assert_eq!(args, [("@tag".into(), None), ("@id".into(), Some(-1))]);
        for len in 0..request.len() {
            assert!(decode(&request[..len]).is_err(), "truncated to {len}");
        }
    }

    #[test]
    fn page_rpc_preserves_reversed_names_and_values_for_the_compiler() {
        let sql = "SELECT TOP (@take) Id, Name FROM dbo.Customers WHERE Id > @last ORDER BY Id";
        for bound in [i32::MIN, 16, 256, i32::MAX] {
            let mut request = PROC.to_vec();
            request[4] = 2; // SqlClient's RPC_NOMETADATA option
            text(&mut request, sql, None);
            text(&mut request, "@take int, @last int", None);
            argument(&mut request, "@last", &[INTN, 4, 4]);
            request.extend(bound.to_le_bytes());
            argument(&mut request, "@TAKE", &[INTN, 4, 4, 16, 0, 0, 0]);
            let (statement, args) = decode(&request).unwrap();
            assert_eq!(statement, sql);
            assert_eq!(
                args,
                [("@last".into(), Some(bound)), ("@TAKE".into(), Some(16))]
            );
        }
    }

    #[test]
    fn named_procedure_and_plp_chunks() {
        let proc = "sys.sp_executesql";
        let mut request = (proc.len() as u16).to_le_bytes().to_vec();
        request.extend(unicode(proc));
        request.extend([0, 0]);
        text(&mut request, SQL, Some(UNKNOWN_PLP_SIZE));
        text(&mut request, "@id int", Some(14));
        argument(&mut request, "@id", &[INT4, 7, 0, 0, 0]);
        assert_eq!(
            decode(&request).unwrap(),
            (SQL.into(), vec![("@id".into(), Some(7))])
        );
        for len in 0..request.len() {
            assert!(decode(&request[..len]).is_err());
        }
    }

    #[test]
    fn sqlclient_rpc_options() {
        let mut request = header("@id int");
        argument(&mut request, "@id", &[INTN, 4, 0]);
        request[4] = 2;
        assert!(decode(&request).is_ok());
        request[4] = 4;
        assert!(decode(&request).is_err());
    }

    #[test]
    fn unsupported_requests_are_rejected_as_a_whole() {
        let mut request = header("@id int");
        argument(&mut request, "@id", &[INTN, 4, 0]);
        assert!(decode(&request).is_ok());
        for (index, invalid) in [
            (2, 11),
            (4, 1),
            (request.len() - 4, 1),
            (request.len() - 2, 8),
        ] {
            let mut bad = request.clone();
            bad[index] = invalid;
            assert!(decode(&bad).is_err());
        }
        request.push(0xff);
        request.extend(PROC);
        assert!(decode(&request).is_err());
        assert!(decode(&vec![0; MAX_BODY + 1]).is_err());
        for decl in [
            "@foo int",
            "@id int output",
            "@id bit",
            "id int",
            "@id int,",
            "@ID int,@id int",
        ] {
            let mut bad = header(decl);
            argument(&mut bad, "@id", &[INTN, 4, 0]);
            assert!(decode(&bad).is_err());
        }
    }

    #[test]
    fn malformed_plp_and_surrogates_are_rejected() {
        for total in [0, u64::MAX, 3] {
            let mut body = Vec::new();
            text(&mut body, SQL, Some(total));
            let mut reader = Reader(&body);
            assert_eq!(reader.parameter_name().unwrap(), "");
            assert!(reader.text().is_err());
        }
        assert!(utf16(&[0xd0]).is_err());
        assert!(utf16(&[0, 0xd8]).is_err());
    }
}
