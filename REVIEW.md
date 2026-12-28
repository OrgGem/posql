<!-- posql-review: source-branch=g97/b-compiler reviewed-commit=c1d54fab74f2c4202f35ea373a5f6455693d151b updated=2026-12-28T19:22:08Z -->
# Review: `g97/b-compiler`

**Commit đã review:** `c1d54fa` · **So với:** `plan/g9.7` (`5c7e8be`, nền kế hoạch đã chốt)

**Lưu ý về cách G9.7 tổ chức nhánh.** Cross-merge liên tục như G9.3–G9.6. `git log g97/b-compiler ^plan/g9.7 ^g97/a-tds ^g97/c-postgres ^g97/d-integration` còn lại 3 commit B thực sự sở hữu (`c1d54fa`, `1b5469e`, `3984018`); các nền dùng chung (`b66666f` D core, `58f04c8`/`b9623a8`/`c041c55`/`db55bc7` các commit B96.x nền tảng) đã merge sớm sang A/C. Review đọc toàn bộ phần B sở hữu theo file path (`crates/posql-catalog/src/lib.rs`, `crates/posql-compiler/src/catalog.rs`, `catalog/resolve/relational/read/**`).

## Luồng xử lý: một arena hậu tố (postorder) có kiểu, dùng chung cho WHERE/CASE/COUNT/EXISTS

`posql-core/src/read.rs` (D giao, B tiêu thụ) định nghĩa `ReadProof{nodes, outputs, filter, groups, having, order}` — một mảng `ReadNode` được đánh số theo thứ tự phụ thuộc, mỗi nút giữ `ReadOp` (toán tử), `Kind`, `nullable`. `resolve/relational/read.rs::applies()` là cổng dispatch: kiểm cấu trúc AST thuần túy (không FROM = gốc bit; TOP không ORDER BY = tra cứu đơn; JOIN có trang + GROUP BY; điều kiện WHERE "mở rộng" — hằng int so hằng int, LIKE, decimal trong JOIN có trang, IN hơn 16 mục; CASE nhiều nhánh) — không bao giờ dựa vào alias, tên bảng, giá trị tham số hay độ dài chuỗi, đúng câu ADR 0013 đã cam kết ("Không phân tuyến theo tên alias, bảng, giá trị tham số..."). Khi khớp, `read::compile` dựng `ReadProof` rồi bọc trong **một** `RelationPlan` duy nhất (kể cả khi chỉ có một nguồn) — tái dùng đúng cấu trúc đã có từ G9.4 thay vì tạo một loại kế hoạch thứ năm.

## Rủi ro 1 và 3 của review kế hoạch đã được đóng bằng một bộ thử độc lập, không chỉ test đơn vị trong crate

Review `plan/g9.7` (`ff7e936`) của tôi nêu hai câu hỏi cụ thể: (1) gốc bit từ `EXISTS` phân biệt thế nào với EXISTS tương quan của G9.5 và EXISTS-ở-gốc-phân-trang của G9.6 khi cả ba đều bắt đầu bằng `EXISTS (SELECT ...)`; (3) con số đệm IN "12 → 20" của EF Core có phải một giả định ẩn về hành vi provider hay không. Commit `c1d54fa` thêm `docs/g9.7/dispatch.rs` — một chương trình Rust độc lập (không nằm trong crate, chạy bằng `rustc` nối thẳng vào rlib đã build) — và `docs/streams/b-compiler.md` dẫn thẳng `https://github.com/OrgGem/posql/blob/ff7e936.../REVIEW.md`, khớp đúng SHA review của tôi. Tôi tự dựng worktree sạch tại `g97/integration@72b5b58`, chạy đúng `bash docs/g9.7/dispatch.sh`:

```
PASS three distinct EXISTS routes, two invalid forms, 20 independent IN slots
```

Chương trình xác nhận bằng assertion thật (không chỉ in log): gốc bit `CASE WHEN EXISTS(...)` dùng `spec.relation.is_some() && spec.read.is_some()`, EXISTS tương quan có FROM dùng `spec.scoped.is_some()`, và miền trang (`PageDomain::Exists`) chỉ là một thuộc tính **thêm vào** trên `scoped` khi có TOP — ba con đường tách biệt hoàn toàn theo cấu trúc AST (có/không FROM), không chỉ theo may rủi thứ tự thử. Hai dạng trộn sai (`bit EXISTS` kèm `FROM`, EXISTS tương quan kèm `TOP` nhưng không `ORDER BY` lại thiếu FROM đúng dạng) đều bị từ chối. Về câu hỏi 3, `docs/streams/b-compiler.md` viết thẳng: "12 → 20 là dữ liệu quan sát của EF Core 10.0.6, cần ghi nhận lại sau khi đổi provider" — tức nhóm xác nhận đây đúng là một giả định phụ thuộc phiên bản provider, không phải một hằng số phổ quát, và ghi rõ ra thay vì giấu trong code.

## Rủi ro 2 (RelationPlan dùng chung, cần C kiểm độc lập) — một lỗi thật đã bị bắt trước khi niêm phong

Đáng chú ý nhất: `docs/g9.7/results.md` tự thuật lại một phát hiện qua **rà soát chéo** (không phải từ review của tôi, mà nội bộ giữa B và C): "cờ NULL của CASE và khóa cache có thể thay đổi theo giá trị bind" ở một bản trung gian (`d464ec0`). Đây chính xác là loại lỗi rủi ro 2 của tôi cảnh báo — một chứng cứ cấu trúc (`ReadProof`) vô tình mang theo ảnh hưởng của *giá trị* bind thay vì chỉ *hình dạng* câu. Bản sửa (ngoài nhánh B, xem review `g97/c-postgres` cho chi tiết patch) phân biệt rõ `ReadOp::Slot` (tham số đặt tên, luôn coi là nullable bất kể giá trị hiện tại — "Nullability belongs to the declaration") với `ReadOp::Literal` (hằng, luôn `Int(Some(_))`, không nullable). Đây là bằng chứng cụ thể rằng kỷ luật "C kiểm khớp hai chiều, không tin cờ boolean do B gửi" không chỉ là khẩu hiệu — nó thực sự bắt được một lỗi trước khi mốc được niêm phong.

## Rủi ro / góp ý còn lại

Không còn góp ý mở nào từ phía tôi cho riêng nhánh B — cả ba điểm ở review kế hoạch đã có bằng chứng cụ thể (một bộ thử độc lập cho rủi ro 1/3, một bản sửa đã kiểm cho rủi ro 2). Một ghi chú nhỏ: `applies()` trong `read.rs` gọi `Sources::parse` *trong lúc dispatch* (trước khi plan chính thức được dựng) để kiểm kiểu cột cho nhánh "decimal trong JOIN có trang" — nghĩa là dispatch không còn là một hàm thuần cú pháp 100% (phải tra catalog). Không sai (ADR cho phép dispatch dựa trên cấu trúc đã phân giải một phần), nhưng khác với phát biểu "Không phân tuyến theo... giá trị tham số" nếu đọc quá sát nghĩa — ở đây là tra *kiểu cột*, không phải giá trị, nên vẫn đúng tinh thần, chỉ đáng một dòng chú thích làm rõ ranh giới "cấu trúc" bao gồm cả kiểu catalog tĩnh.

## Đã chạy kiểm để xác minh

Từ worktree sạch (target riêng, không dùng chung với các nhánh khác để tránh cache chéo — xem ghi chú ở review `g97/integration`) tại `c1d54fa`: `cargo test --locked --workspace --all-features` → 340 passed, 13 ignored; mặc định không kiểm riêng ở nhánh này (xem review `g97/integration` cho con số toàn bản ghép). `cargo clippy --workspace --all-targets --all-features -- -D warnings` và `cargo fmt --all --check` đều sạch. Đã tự biên dịch và chạy `docs/g9.7/dispatch.sh` (xem trên).

## Kết luận

Không có vấn đề chặn. Thiết kế dispatch tái dùng đúng cấu trúc cũ, không tạo loại kế hoạch mới ngoài cần thiết, và cả ba rủi ro tôi nêu ở review kế hoạch đều có bằng chứng cụ thể (bộ thử độc lập hoặc bản sửa đã kiểm) — bao gồm một lỗi thật (cache theo giá trị bind) được bắt và sửa trước khi niêm phong.
