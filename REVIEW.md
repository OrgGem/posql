<!-- posql-review: source-branch=g92/c-postgres reviewed-commit=2e535fb3cd97602ee48ad848b74b210fb78195f7 updated=2026-12-26T11:30:00Z -->
# Review: `g92/c-postgres`

**Commit đã review:** `2e535fb` · **So với:** `plan/g9.2` (`6c91e36`, nhánh cha thực sự)

## Phạm vi thay đổi

Hai commit: `4997017` (dùng chung bốn luồng) và `2e535fb` (phần riêng luồng C: `posql-postgres`). Nhánh phụ thuộc vào `CatalogSnapshot::format()/epoch()/joins()` của luồng B nên **không tự build độc lập** (`cargo check -p posql-postgres` báo thiếu các phương thức đó) — cùng tình huống như `g92/a-tds`, hệ quả của mô hình bốn luồng tách từ một SHA kế hoạch, không phải lỗi của C.

## Code flow

```
begin_locked(client, snapshot, plan, cache, profile)
    │  LOCK TABLE ONLY <bảng chính> [, ONLY <bảng JOIN>] theo thứ tự tên vật lý
    │  (lock_sql giờ nhận iterator bất kỳ thứ tự, tự sort_unstable_by_key — test
    │  "locks_quote_both_components_and_follow_physical_order" xác nhận thứ tự
    │  khóa độc lập với thứ tự FROM/JOIN trong câu T-SQL)
    ▼
verify() mỗi bảng ── truy vấn pg_catalog: oid, atttypid/atttypmod, nullable,
    │                collation=default, vị trí trong PK, encoding server = UTF8 (mới),
    │                và (format 2) attnum từng cột để verify_fk tra cứu lại
    ▼
verify_fk() nếu có JOIN ── EXISTS trên pg_constraint: contype='f', convalidated,
    │                      đúng (conrelid,conkey) → (confrelid,confkey) — xác nhận
    │                      lại trực tiếp trên PG quan hệ mà catalog chỉ "khai báo"
    ▼
outputs(plan, first, second) ── với mỗi cột đầu ra, đối chiếu OutputOrigin (occurrence +
    │                           column_id từ compiler) với oid/attnum THẬT vừa verify —
    │                           xây Checked{ids, origins} để check_origins() so khớp
    │                           với statement.columns() PG trả về sau prepare
    ▼
read_rows() ── valid_plan() kiểm epoch khớp + tham số rỗng (format 2 không dùng params cũ)
               trước khi chạy; nếu plan là COUNT(*) thì còn kiểm thêm: đúng 1 hàng,
               giá trị không NULL, >= 0 (aggregate guard) trước khi coi là thành công
```

## Tính năng mới cụ thể

1. **Xác minh FK dưới cùng một giao dịch với khóa bảng** (`verify_fk`): không tin catalog khai báo đúng quan hệ — tra `pg_constraint` thật, đòi `convalidated` (từ chối FK `NOT VALID`) và đúng cột cả hai chiều. Test fixture Python `pg92.py` (luồng D cung cấp, nhưng C định nghĩa kịch bản `CHANGES` dùng) dựng đúng các ca: FK bị xoá, FK chưa validate, đổi bảng đích, đổi cột, thu hồi quyền SELECT một trong hai phía, đổi collation, cấp quyền ghi gián tiếp qua role kế thừa — đây là một ma trận kiểm negative-test khá đầy đủ cho một tính năng mới.
2. **Kiểm nguồn gốc cột đầu ra hai lớp** (`Checked::check_origins`): lớp 1 ở compiler (B) gắn `OutputOrigin` lúc sinh SQL; lớp 2 ở đây đối chiếu lại bằng `table_oid()/column_id()` mà PG **thực sự** trả về sau `prepare_typed` — chặn đúng kiểu lỗi "catalog nói cột X nhưng PG âm thầm trả cột khác do đổi schema giữa lúc verify và lúc query" (dù về lý thuyết khó xảy ra trong cùng transaction, đây là phòng thủ hợp lý).
3. **Cache prepared statement theo kiểu, không theo giá trị** (`TypedKey`): khóa cache gồm `epoch + join + Vec<BindKind>` (int hay nvarchar, không gồm giá trị thật) — tránh 2 lỗi khác nhau: (a) dùng lại statement cũ sau khi catalog đổi epoch (PG có thể đã đổi schema), (b) dùng lại statement khi kiểu bind đổi (ví dụ đổi từ so `Int` sang so `NVarChar` dù cùng SQL text do sqlparser sinh trùng — thực ra khó trùng SQL nhưng khác kiểu, nhưng test `typed_cache_tracks_epoch_join_and_declarations_not_values` kiểm rõ ràng tiêu chí "giá trị đổi → vẫn hit, kiểu/epoch/join đổi → miss").
4. **Guard riêng cho kết quả COUNT**: `read_rows()` giờ có nhánh `aggregate` bắt buộc đúng 1 hàng `Value::Int(0..)` không NULL — nếu PG trả 0 hàng hoặc giá trị âm/NULL (không nên xảy ra với `count(*)::integer` nhưng vẫn kiểm), coi là `MISMATCH` thay vì tin tưởng mù quáng kết quả PG.

## Rủi ro / góp ý

1. **Test tự động không chạy được trong môi trường này**: `catalog_lab.rs` (278 dòng, feature `catalog-lab`) và `tests/clients/orm/pg92.py` cần PostgreSQL thật qua Docker. Đã xác nhận code **compile** được với feature bật (`cargo test -p posql-postgres --features catalog-lab --lib catalog_lab --no-run` qua ở review `g92/integration`), nhưng không thể tự chạy để xác minh 9 kịch bản âm tính thực sự pass trong phiên review này — kết quả "PASS" cho các ca này trong `docs/g9.2/results.md` (nhánh ghép) dựa trên lời khai của tác giả, không phải bằng chứng độc lập tôi tái tạo được.
2. **`read_catalog`/`verify` thêm kiểm `current_setting('server_encoding') = 'UTF8'`** (cột thứ 10 trong `CHECK`) — đúng hướng vì R04 so sánh NVARCHAR qua TEXT phụ thuộc encoding; tuy nhiên kiểm này áp dụng **mỗi bảng** trong vòng lặp `verify()` dù giá trị là thuộc tính toàn server, không phải theo bảng — không sai (test điều kiện nhiều lần không ảnh hưởng đúng/sai) nhưng hơi dư thừa về mặt câu lệnh so với kiểm 1 lần trong `probe()`. Không đáng kể, không chặn.

## Đã chạy kiểm để xác minh

Không thể `cargo test -p posql-postgres` đứng một mình (thiếu API từ B, như đã nêu). Toàn bộ test không cần PG thật của crate này (bao gồm cả các test mới ở `catalog.rs`/`prepared.rs` nêu trên) đã được xác minh **pass** ở review `g92/integration` trên bản ghép `addb279` (22 test `posql-postgres`, 4 ignored — các ca cần PG thật). `cargo clippy --all-targets -- -D warnings` cho toàn workspace ở bản ghép cũng sạch.

## Kết luận

Phần việc của luồng C đúng trọng tâm "xác minh những gì catalog/compiler khai báo trước khi tin dùng": khóa đúng thứ tự, xác minh schema + FK thật trên PG trong cùng giao dịch, đối chiếu nguồn gốc cột đầu ra, và cache theo kiểu chứ không theo giá trị. Không phát hiện vấn đề cần chặn từ việc đọc code; phần kiểm với PostgreSQL thật (`catalog-lab`) chỉ được xác minh là biên dịch được, chưa chạy được trong phiên review này do thiếu môi trường Docker/PG.
