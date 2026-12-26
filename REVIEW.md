<!-- posql-review: source-branch=plan/g9.2 reviewed-commit=6c91e369ce1d76b615f045b80fa88892c5298aff updated=2026-12-26T06:00:00Z -->
# Review: `plan/g9.2`

**Commit đã review:** `a2678e5` · **So với:** `g91/integration` (`4b541ed`, nhánh cha thực sự)

## Phạm vi thay đổi

Đây lại là **nhánh thuần kế hoạch**, giống `plan/g8.1` và `plan/g9` trước đó — không có file nào trong `crates/` hay `tests/` thay đổi. 16 file, toàn bộ là tài liệu:

- `docs/decisions/0008-g92.md` — ADR đề xuất, bổ sung ADR 0006/0007.
- `docs/g9.2.md`, `docs/g9.2/acceptance.md`, `docs/g9.2/cases.json` — kế hoạch và tiêu chí nghiệm thu chi tiết cho G9.2.
- Cập nhật `docs/streams/{a-tds,b-compiler,c-postgres,d-integration}.md` với mục "Bàn giao G9.2" theo 4 giai đoạn (B92.1–B92.4).
- Sửa nhỏ `docs/architecture.md`, `docs/contracts.md`, `docs/coordination.md`, `docs/plan.md`, `docs/roadmap.md`, `docs/status.md`, `README.md`.

Vì không có code, phần dưới đây review **chất lượng của bản thiết kế** thay vì code flow — vẫn đúng tinh thần "review tính năng đã/sắp implement" vì ADR này mô tả rất cụ thể ngữ nghĩa Rust sắp viết.

## G9.2 giải quyết đúng 3 khoảng trống đã nêu trong review `g91/integration`

Kế hoạch này bám sát và giải quyết trực tiếp các giới hạn tôi đã nêu khi review `g91/integration`:

| Giới hạn đã nêu ở G9.1 | G9.2 giải quyết bằng |
|---|---|
| Bind tham số chỉ nhận `i32`, không lọc được theo chuỗi | `BindValue::NVarChar { units, value }` xuyên suốt A→B, cộng quy tắc so sánh `=` tường minh (R04) |
| Không có COUNT/aggregate | `COUNT(*)` một bảng, không nhóm, không DISTINCT (R05) |
| Chỉ 1 bảng, không JOIN | JOIN 2 bảng theo đúng 1 cặp FK→PK đã khai báo trong TOML và được C xác minh lại trên `pg_constraint` (R06) |

Đây là tín hiệu tốt: nhóm phát triển đang đi đúng lộ trình tăng dần, không nhảy cóc sang ghi dữ liệu/transaction/stored procedure trước khi hoàn thiện đường đọc.

## Điểm thiết kế đáng khen

1. **Quy tắc so sánh chuỗi được định nghĩa tường minh, không mập mờ.** ADR phát SQL cụ thể:
   ```sql
   (pg_catalog.rtrim(t0."customer_name"::text, ' ') COLLATE pg_catalog."C")
     = (pg_catalog.rtrim($1::text, ' ') COLLATE pg_catalog."C")
   ```
   nghĩa là so sánh **phân biệt hoa thường, phân biệt dấu**, chỉ bỏ khoảng trắng cuối — và ADR tự ghi rõ "Không suy diễn từ collation TDS sang quy tắc mặc định của SQL Server. Đây là quy tắc lab tường minh." Đây là lựa chọn đúng: thà một quy tắc hẹp, tường minh còn hơn cố đoán ngữ nghĩa collation của SQL Server rồi sai âm thầm.

2. **JOIN chỉ theo quan hệ đã khai báo + xác minh lại trên PG**, không suy luận qua tên cột trùng nhau — tránh đúng bẫy "ngầm cấp quyền qua tên cột" mà review trước lo ngại.

3. **Cơ chế nạp lại catalog (hot-reload) được thiết kế cẩn thận hơn mong đợi** cho một tính năng không ai yêu cầu nhưng cần thiết khi catalog giờ là cấu hình ngoài: versioning theo epoch, cấm xóa/tái dùng ID, `rename_from` tường minh thay vì suy luận, phiên đăng nhập ghim đúng 1 epoch từ lúc bắt đầu tới lúc trả hàng cuối, drain có thời hạn (`POSQL_DRAIN_SECONDS`), SIGTERM luôn thắng SIGHUP. Đây là các chi tiết mà nhiều hệ thống hot-reload thực tế hay bỏ sót (split-brain giữa 2 phiên bản cấu hình, ID bị tái sử dụng).

4. **Tiêu chí nghiệm thu rất cụ thể và có thể đo được** (`docs/g9.2/acceptance.md`): bảng 18 tổ hợp × 3 client = 84 biến thể, từng mã ca (RPC-92, TEXT-92, COUNT-92, JOIN-92, PG-92, CACHE-92, RELOAD-92, CANCEL-92, BACK-92, LAB-92) có điều kiện đạt rõ ràng, có cả ca đối chiếu ngược với 5 câu LINQ gốc của G9.0.

## Rủi ro / góp ý cần cân nhắc trước khi triển khai

1. **Divergence về case-sensitivity là rủi ro tương thích thật, không chỉ lý thuyết.** SQL Server mặc định dùng collation phân biệt-hoa-thường=**false** (`SQL_Latin1_General_CP1_CI_AS` hoặc tương đương) cho hầu hết schema thực tế. G9.2 chọn so sánh **phân biệt hoa/thường** (COLLATE "C"). Hệ quả: một ứng dụng thật chạy `WHERE Name = 'hue'` mong đợi khớp `'Huế'`/`'HUE'`/`'hue'` như trên SQL Server thật sẽ **chạy thành công nhưng trả sai kết quả** trên PoSQL — đây là lỗi âm thầm (silent wrong data), nguy hiểm hơn nhiều so với kiểu lỗi "từ chối rõ ràng 50001" mà toàn bộ phần còn lại của compiler luôn ưu tiên. ADR có ghi nhận điều này nhưng chỉ ở mức "quy tắc lab tường minh" — nên cân nhắc thêm: (a) gắn nhãn rõ trong tên biến/hợp đồng rằng đây là "ordinal/binary equality", không phải "SQL Server default equality", để không ai nhầm là đã tương thích; (b) để ngỏ khả năng sau này catalog khai báo collation thật của cột PG (`CI_AS`/`CS_AS`) thay vì cố định cứng "C" cho mọi cột `text_ops = "eq_cs_as_space"`.
2. **Phạm vi G9.2 đang gộp 2 nhóm việc khá tách biệt**: (a) mở rộng kiểu dữ liệu/JOIN/COUNT cho đường đọc, và (b) toàn bộ cơ chế vận hành nạp lại catalog không-dừng-dịch-vụ (epoch, SIGHUP, drain, rollback). Nhóm (b) tự nó đã đủ phức tạp để thành một milestone riêng (xem lịch tái hiện RELOAD-92 với 5 bước độc lập). Gộp chung có thể khiến một trong hai phần bị cắt giảm chất lượng khi chạy hết 14 ngày dự kiến. Gợi ý: cân nhắc tách `hot-reload` thành G9.3 riêng nếu lịch 14 ngày bắt đầu trượt, giữ G9.2 tập trung vào R04–R06 (string/count/join) vì đó mới là phần người dùng/ứng dụng thật cảm nhận được trực tiếp.
3. **COUNT tràn `int32` báo 50002 nhưng mã lỗi SQL Server tương đương "cần đối chứng riêng"** — ADR tự nhận đây là nợ kỹ thuật chưa giải quyết (đúng như tôi đã nêu ở review trước: thiếu bảng ánh xạ SQLSTATE/lỗi nội bộ → mã lỗi SQL Server thật). Không chặn G9.2 nhưng nên được đưa vào backlog tường minh thay vì chỉ nằm trong một câu ghi chú.

## Kết luận

Kế hoạch chất lượng cao, bám sát đúng khoảng trống đã xác định, có tiêu chí nghiệm thu đo được rõ ràng. Rủi ro lớn nhất không nằm ở kỹ thuật mà ở **kỳ vọng tương thích**: quy tắc so sánh chuỗi case-sensitive khác mặc định SQL Server cần được truyền đạt rõ ràng ra ngoài tài liệu kỹ thuật nội bộ, nếu không sẽ có ứng dụng "chạy được nhưng sai dữ liệu" — đây là loại lỗi khó phát hiện nhất. Không có gì trong plan này cần chặn lại trước khi bắt đầu code.

## Cập nhật 2026-12-26 UTC · tới commit `6c91e36`

Hai commit mới (`54519eb`, `6c91e36`) chỉ sửa tài liệu — không có file `crates/` hay `tests/` nào thay đổi, nên đây là review quy trình/kế hoạch, không phải code flow.

**Nội dung chính:**

- `AGENTS.md` (mới) và `docs/branch-review.md` (mới, ~130 dòng) hình thức hoá quy ước đặt tên nhánh review (`review/<toàn bộ tên nhánh nguồn>`, giữ nguyên `plan/` và dấu `/` lồng nhau) và vòng đời push → review → xử lý → bàn giao cho cả sáu cặp nhánh dự kiến của G9.2 (`plan/g9.2`, `g92/{a-tds,b-compiler,c-postgres,d-integration,integration}`). Quy ước này khớp với quy tắc đặt tên nhánh review mà bản thân tôi đang áp dụng (`review/<B>` giữ nguyên `/`), nên không có xung đột thực tế giữa tài liệu và quy trình review tự động.
- `docs/g9.2.md` thêm khối "Giới hạn kế hoạch và review" ở đầu (trạng thái, nhánh/nền so sánh, trong/ngoài phạm vi, điều kiện đạt, phụ thuộc) — đúng mẫu mà `docs/branch-review.md` đề ra. Đây là phản hồi trực tiếp cho **G92-REV-1** đã nêu ở bản review trước của chính nhánh này: thêm đoạn "**Giới hạn đối chiếu R04**" nói rõ so sánh chuỗi lab phân biệt hoa/thường và dấu khác mặc định SQL Server, cần xác minh collation đích riêng trước khi áp dụng ứng dụng thật — đúng điều tôi khuyến nghị (gắn nhãn rõ ràng "không phải tương đương mặc định SQL Server").
- `docs/status.md` thêm bảng "Đồng bộ review G9.2" ghi lại chính xác kết luận của bản review trước (`a2678e5`, không có lỗi chặn) và liệt kê ba mục xử lý G92-REV-1/2/3 kèm người nhận — đúng tinh thần "ghi lại người nhận, quyết định, bước tiếp" mà tài liệu mới tự đề ra cho chính nó.
- `docs/g9.2/acceptance.md` thêm một câu giới hạn phạm vi review ở đầu, không đổi nội dung nghiệm thu.

**Một điểm đáng lưu ý (không chặn):** `docs/branch-review.md` phần "Kiểm tra từ GitHub" đề nghị agent phát triển chạy một vòng lặp `while sleep 900; do posql_review_snapshot; done` trong một terminal riêng để tự động dò nhánh mỗi 15 phút trong suốt phiên làm việc. Đây là hướng dẫn vận hành cho agent phát triển/tích hợp (không nhắm vào hệ thống review tự động), nhưng một vòng lặp nền chạy vô thời hạn như vậy dễ bị quên tắt và tốn tài nguyên phiên một cách không cần thiết so với việc kiểm tra theo sự kiện hoặc theo lịch đã có sẵn — đáng cân nhắc thay bằng một bước kiểm tường minh trước các mốc nêu trong bảng, thay vì một tiến trình nền thường trực.

**Không phát hiện vấn đề nào mới cần chặn ở kế hoạch G9.2.** Phần nội dung kỹ thuật (R04–R06, hot-reload, tiêu chí nghiệm thu) không đổi so với lần review trước; thay đổi lần này chỉ củng cố quy trình và đóng vòng phản hồi cho các mục đã nêu.
