<!-- posql-review: source-branch=g99/b-compiler reviewed-commit=661f834792487218493163b5f77ea4ee8a47a20b updated=2027-01-02T07:11:28Z -->

# Review `g99/b-compiler` (G9.9 — biểu thức ngày và số tiền)

## Nền và cách nhánh này ghép

Tách từ `plan/g9.9@8a3941d`, cross-merge với A/C/D. Commit riêng của B:

- `dff0d84` feat(core): mô tả phép ngày và decimal chính xác có giới hạn cho format 9 (nền chung, D cũng nhận làm core của mình).
- `4bc7c8f` B99.1 mở format 9, kế thừa đường v8.
- `9df2ab1` B99.2 phân giải DATEPART, chuyển ngày và biên ngày ở cả SELECT/WHERE.
- `7d73670` B99.3 suy kiểu decimal chính xác, slot có tên, COALESCE dự phòng độc lập.
- `8dd9ea4` B99.3 chứng minh JOIN theo FK, bù NULL và thứ tự đầy đủ cho scalar reads.
- `45c9f6e` B99.4-5 chứng minh T99, đổi tên catalog, biên và đường cũ.
- `1d870d3` **B99 review: route nullable decimal predicates and preserve nested field projections** — sửa sau kiểm chéo với C.
- `661f834` docs(B99): commit đang review.

## Luồng dữ liệu luồng B

`dispatch.rs` (`catalog/resolve/relational/read/computed/dispatch.rs`) là cổng quyết định có đi vào đường format-9 mới hay không, xét **cả SELECT lẫn WHERE cùng lúc theo một hàng đợi duyệt chung** (`pending` trong `applies()`), không xét riêng từng phần — đúng thiết kế ADR 0015 đã nêu ("chỉ cần một vị trí có phép mới để chọn nhánh v9 cho cả câu"). Tín hiệu hoàn toàn dựa trên cấu trúc AST và kiểu cột đã phân giải (`DATEPART`/`DATEDIFF`, `CAST...decimal(12,2)`, phép `*` decimal, `COALESCE(d, 0.0)`), không xét tên bảng, tên biến hay giá trị bind — khớp đúng quy tắc chống rò rỉ tín hiệu văn bản đã cam kết.

`decimal.rs::decimal_pair()` là nơi chứng minh rõ ràng nhất việc **bảng miền phép toán được áp dụng đúng nghĩa đen, không tổng quát hoá ngầm**: `(Op::Plus, D, D)`/`(Op::Minus, D, D)` chỉ khớp khi cả hai toán hạng có kiểu chính xác `D = Decimal{precision:12, scale:2}` — không khớp khi một bên là kết quả đã được nâng lên `(13,2)` từ một phép `+`/`−` trước đó. Tức **phép tổng hợp nhiều tầng (`(a+b)-c` với a,b,c cùng `(12,2)`) bị từ chối bởi cấu trúc kiểu, không phải bị bỏ sót**.

## Xác minh khoảng trống đã nêu ở review kế hoạch (R72)

Ở review `plan/g9.9` (`1207e5f`), tôi nêu rủi ro: bảng miền phép toán trong ADR 0015 chỉ định nghĩa `decimal(12,2) ± decimal(12,2) → decimal(13,2)`, trong khi mô tả R72 ("so sánh tổng của hai giá trị decimal(12,2) với một cột bên kia JOIN rồi trả hiệu") đọc như một phép trừ hỗn hợp `decimal(13,2) − decimal(12,2)` không có quy tắc p/s tường minh.

**Docs `661f834` làm rõ: R72 thực chất có hai phép tính độc lập, không phải một chuỗi.** SQL thật của R72 (`docs/g9.9/commands.jsonl`, dòng R72.01–04): WHERE chỉ cộng hai giá trong cùng bảng Products (`p.Price + p.Price <= l.LineTotal`, `(12,2)+(12,2)→(13,2)` so với cột `(12,2)` — đúng quy tắc "so chính xác ở miền rộng hơn" đã có); SELECT chỉ trừ hai cột trực tiếp khác bảng (`l.LineTotal - p.Price`, cũng `(12,2)−(12,2)→(13,2)`) — không có phép tổng hợp ba toán hạng nào cả. Tôi đã tự đọc đúng `R72` trong `crates/posql-compiler/src/catalog/computed_tests.rs:238` và xác nhận: `p.sql` sinh ra chứa cả hai phép `(t0."line_total" - t1."price")::numeric(13,2)` và `(t1."price" + t1."price")::numeric(13,2) <= t0."line_total"` — đúng là hai node riêng biệt, không lồng nhau.

Quan trọng hơn: `computed_tests.rs:342-345` có **test tường minh từ chối chính xác phép tổng hợp ba toán hạng mà tôi lo ngại**: `reject(&R72.replace(...).replace("l.LineTotal-p.Price", "(p.Price+p.Price)-l.LineTotal"))` — biến thể `(Price+Price)-LineTotal` (đúng dạng `decimal(13,2) − decimal(12,2)` tôi nêu) bị từ chối thẳng, không được compile. Và `tests/clients/orm/compose99.py` (do D thêm ở `691387e`) có ca `"mixed-difference"` độc lập kiểm đúng cùng điều đó trên schema đổi tên, kỳ vọng `None` (từ chối). Vậy khoảng trống tôi nêu đã được đóng triệt để: không phải bằng cách thêm quy tắc p/s cho trường hợp hỗn hợp, mà bằng cách làm rõ R72 không cần tới nó, **và** thêm test xác nhận trường hợp hỗn hợp thật sự bị từ chối (an toàn — sai thì báo lỗi, không âm thầm tính sai).

## Lỗi cross-review B/C đã sửa (`1d870d3`)

Theo `661f834`: kiểm chéo giữa B và C phát hiện hai lỗi tại `5135493` trước khi sửa ở `1d870d3`:
1. **B bỏ sót `COALESCE(Amount,Amount) IS NULL`** — một so sánh COALESCE hợp lệ thuộc đường cũ (v8) đã không được giữ đúng route, cần B định tuyến lại cho WHERE có COALESCE fallback không kèm phép tính khác.
2. **Phân giải sai cột còn trong ngoặc** — cột dạng `(p.Price) AS Cost` có nguy cơ bị hệ thống dispatch mới coi là một "biểu thức chưa biết" thay vì giữ nguyên ánh xạ/nhãn gốc.

Tôi xác nhận cả hai đã có test hồi quy tương ứng: `nullable_decimal_fallback_in_predicates_preserves_legacy_comparisons` (dòng 349) và `parenthesized_fields_keep_their_original_mapping_and_label` (dòng 389) trong `computed_tests.rs`, cả hai pass trong lần chạy test của tôi.

## Rủi ro và giới hạn còn lại

1. Không tìm thấy lỗi đúng/sai mới trong phần code thuộc luồng B kỳ này — cả khoảng trống tôi nêu ở review kế hoạch và hai lỗi cross-review đều đã đóng bằng commit + test cụ thể.
2. **`decimal_pair` là một bảng khớp mẫu đóng (closed match)**, đúng triết lý "miền phép toán đóng có chủ đích" của ADR — nhưng nghĩa là mọi phép tính decimal đa tầng tương lai (nếu G9.10+ muốn hỗ trợ) sẽ cần mở rộng từng dòng thủ công, không có cơ chế tổng quát. Đây là đánh đổi thiết kế hợp lý cho milestone này (an toàn hơn tổng quát hoá sớm), chỉ ghi lại để milestone sau biết điểm sẽ cần mở rộng.

## Đã chạy kiểm để xác minh

Worktree riêng `/tmp/g99verify/wt-b-compiler`, `CARGO_TARGET_DIR` cô lập.

```
cargo test --locked --workspace        → 405 passed; 0 failed
cargo clippy --locked --workspace --all-targets -- -D warnings → sạch
cargo fmt --all --check                 → sạch
```

Độc lập biên dịch một harness liên kết trực tiếp `posql-catalog`/`posql-compiler` build từ chính nhánh này, nạp `docs/g9.9/commands.jsonl`: **40/40 lệnh biên dịch thành công với catalog v9**.

## Kết luận

Nhánh B hiện thực đúng phần lõi khó nhất của G9.9: một cổng dispatch xét cả câu theo cấu trúc AST thuần, và một bảng kiểu decimal đóng, từ chối rõ ràng thay vì suy luận ngầm các tổ hợp chưa được chứng minh. Khoảng trống tôi nêu ở review kế hoạch (R72) đã được làm rõ và đóng bằng test từ chối tường minh. Hai lỗi tìm được qua cross-review B/C cũng đã sửa và có test hồi quy. Không có vấn đề đúng/sai nào còn lại ở phần code thuộc luồng B.
