<!-- posql-review: source-branch=g92/b-compiler reviewed-commit=aaaf091453fd638015c5c828cab42681ad6f52ec updated=2026-12-26T11:30:00Z -->
# Review: `g92/b-compiler`

**Commit đã review:** `aaaf091` · **So với:** `plan/g9.2` (`6c91e36`, nhánh cha thực sự)

## Phạm vi thay đổi

Hai commit: `4997017` (dùng chung bốn luồng, xem review `g92/a-tds`) và `aaaf091` (phần riêng luồng B) — đúng hai crate được giao: `posql-catalog` và `posql-compiler`. Đây là luồng sở hữu các API mà A và C cần (`CatalogSnapshot::format/epoch/joins/reload`, `compile_catalog_typed`), nên crate `posql-catalog` + `posql-compiler` build và test được **độc lập**, không như A/C.

## Code flow

```
TOML format=2 (lab-v2.toml) ──> CatalogSnapshot::parse()
    │  validate rename_from (chỉ format 2), text_ops "eq_cs_as_space" (chỉ format 2),
    │  [[joins]] từ=[bảng,cột int FK] đến=[bảng,PK đơn] — kiểm tồn tại + kiểu ngay lúc parse
    │  fingerprint SHA-256 domain-tag khác theo format, gồm cả text_equality và danh sách joins
    ▼
compile_catalog_typed(catalog, sql, &[(name, BindValue)])
    │  chỉ nhận khi catalog.format() == 2 (từ chối UNSUPPORTED nếu không)
    ▼ resolve::resolve() — Scope{primary, joined} thay vì Scope{table} đơn bảng cũ
    │    - project(): cho phép COUNT(*) khi 1 cột, không JOIN, qua helper function()
    │      (được rút ra dùng chung với sales.rs thay vì copy)
    │    - filter(): nếu so sánh "=" giữa cột text_equality và tham số @named
    │      → Predicate::TextEqual (rtrim + COLLATE "C" cả hai vế), không rơi vào
    │      nhánh Integer::Bind/Compare chung
    │    - Scope::new(): nếu có đúng 1 JOIN (INNER/LEFT) giữa 2 bảng có alias khác
    │      nhau, khớp đúng một cặp đã khai báo trong catalog.joins() theo cả hai
    │      chiều toán hạng "="
    ▼ ResolvedPlan::emit() — Some(epoch) thì sinh CatalogPlan{epoch, join, params: Vec<BindValue>, outputs}
      thay vì Vec<Option<i32>> cũ; None (format 1) vẫn ép kiểu về int để tương thích ngược
```

## Tính năng mới cụ thể

| Tính năng | Trước (G9.1, format 1) | Sau (G9.2, format 2) |
|---|---|---|
| Lọc chuỗi | Không (chỉ chiếu `NVarChar`) | `= @param` và `IS [NOT] NULL` trên cột đánh dấu `eq_cs_as_space`, phát SQL `rtrim(...COLLATE "C") = rtrim(...COLLATE "C")` |
| COUNT | Không | `COUNT(*)` đơn, 1 bảng, không JOIN/ORDER/paging cùng lúc — `Output::CountStar` có nguồn riêng `OutputOrigin::CountStar` |
| JOIN | Không (`[TableWithJoins { joins: [] }]` bắt buộc) | Đúng 1 INNER/LEFT theo FK int→PK đơn **đã khai báo trong catalog**, không suy luận qua tên cột trùng |
| Nạp lại catalog | Không có khái niệm epoch | `reload()` so sánh ngữ nghĩa (`role/database/joins` phải giữ nguyên), theo dõi `rename_from` qua tập `retired: HashSet<Name>` để cấm tái dùng tên cũ hoặc đảo tên (swap) |

## Điểm thiết kế đáng chú ý

1. **`reload.rs` (mới, trong `posql-catalog`) là nơi giữ bất biến khó nhất của toàn bộ tính năng nạp lại**: `remember_renames()` nạp các `rename_from` cũ vào `retired` trước khi kiểm tên mới, nên nếu ai đó cố đổi tên A→B rồi B→A ở hai lần reload liên tiếp sẽ bị chặn ở `check_names()` (tên "A" vẫn nằm trong `retired`). `check_rename()` còn phân biệt đúng 2 trường hợp dễ nhầm: tên đổi nhưng thiếu marker → lỗi; tên *không* đổi nhưng marker vẫn còn treo từ lần trước mà không khớp "marker cũ" → cũng lỗi (chặn marker "mồ côi" sống sót qua nhiều lần reload).
2. **JOIN chỉ được chấp nhận khi khớp đúng quan hệ đã khai báo tĩnh trong TOML** (`catalog.joins().contains(&pair)`), không suy luận qua tên cột trùng nhau giữa hai bảng — đúng tinh thần "không cấp quyền ngầm qua tên cột" mà review G9.1 trước đó đã nhấn mạnh. `verify_fk` ở luồng C còn xác minh lại quan hệ này trực tiếp trên `pg_constraint`, nên đây là kiểm tra hai lớp (catalog khai báo + PG xác nhận thật).
3. **`TextEqual` chỉ được chọn khi vế còn lại là tham số `@name` chưa có dấu ngoặc** (`id.quote_style.is_none() && id.value.starts_with('@')`) — tức biểu thức dạng `'literal' = Name` hay `Name = 'literal'` (hằng chuỗi) sẽ rơi xuống nhánh `operand()` chung, vốn không hỗ trợ `Kind::NVarChar`, nên bị `UNSUPPORTED` — đúng ý định "chỉ mở so khớp tham số, không mở literal" ghi trong ADR 0008.

## Rủi ro / góp ý

1. **`check_names()` giới hạn `retired.len() > 16_384` mới từ chối** — nghĩa là lịch sử rename tích lũy *trong một tiến trình* (không ghi đĩa, như tài liệu `branch-review.md`/`contracts.md` đã nêu rõ "lịch sử tên đã bỏ chỉ tích lũy trong tiến trình"). Đây là giới hạn đã công bố, không phải lỗi, nhưng đáng nhắc lại: sau một lần khởi động lại tiến trình, tên đã "retired" trước đó không còn bị chặn tái dùng — vận hành (D) phải tự đối chiếu lịch sử Git như tài liệu đã ghi, không phải phần mềm tự đảm bảo xuyên suốt vòng đời container.
2. **`fingerprint()` cho format 2 băm thêm `text_equality` và danh sách joins nhưng không băm `rename_from`** — hợp lý vì `rename_from` chỉ là chỉ dẫn chuyển đổi một lần, không phải phần ngữ nghĩa ổn định của catalog; đã xác nhận đúng chủ đích qua test `reload_changes_logical_names_and_epoch_without_remapping_the_physical_column`.

## Đã chạy kiểm để xác minh

`cargo test -p posql-catalog -p posql-compiler` trên đúng `aaaf091`: **8/8** (catalog) và **50/50, 1 ignored** (compiler) pass, không có test nào fail. `cargo clippy -p posql-catalog -p posql-compiler --all-targets -- -D warnings` sạch.

## Kết luận

Luồng B triển khai đúng ba điểm mở rộng cú pháp (R04 chuỗi, R05 COUNT, R06 JOIN) theo đúng giới hạn đã nêu ở review kế hoạch `plan/g9.2`, và cơ chế reload với theo dõi rename là phần thiết kế chắc tay nhất của cả đợt này — xử lý đúng các trường hợp biên (đảo tên, marker mồ côi, tái dùng ID) mà nhiều hệ thống hot-reload thực tế hay bỏ sót. Không có vấn đề cần chặn.
