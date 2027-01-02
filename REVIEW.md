<!-- posql-review: source-branch=g99/c-postgres reviewed-commit=b273418a763df3bfb5dfe17503c4cd58aab8910d updated=2027-01-02T07:11:28Z -->

# Review `g99/c-postgres` (G9.9 — biểu thức ngày và số tiền)

## Nền và cách nhánh này ghép

Tách từ `plan/g9.9@8a3941d`, cross-merge với A/B/D. Commit riêng của C (sau khi loại merge commit nhận từ B):

- `bdb57e6` feat(core): giữ cờ đường biểu thức khi chỉ điều kiện lọc có phép tính (`RelationPlan.expression_read`).
- `433bce3` test(postgres): bác nguồn gốc ngày bị đổi, hợp đồng slot, khả năng nhìn thấy và khóa sắp xếp.
- `3cf4506` test(postgres): yêu cầu hằng decimal khác nhau và tính lại precision lồng.
- `671bfef` **fix(postgres): verify first-use order for hidden format 9 inputs and bound dependency claims**.
- `da07ace` test(postgres): chốt rollback và chuyển trạng thái khóa theo chủ TLS, kiểm metadata decimal chính xác.
- `0bf882b` **fix(postgres): require expression proof for computed filters with mapped outputs** — sửa sau kiểm chéo với B.
- `7a842d7`, `b273418` docs(postgres) — commit đang review.

## Hai lỗi thật đã tìm và sửa trong nhánh C

Cả hai dưới đây là lỗi đúng/sai thuộc loại "bằng chứng có thể giả mạo/bỏ sót mà không bị phát hiện" — cùng hạng mục nghiêm trọng với lỗi `ReadOp::Slot` nullability-theo-giá-trị của G9.7, dù ở đây được tìm và sửa trong chính quá trình phát triển (kiểm chéo B/C), không phải do tôi phát hiện.

**1. `0bf882b` — thiếu chứng cứ biểu thức khi mọi cột chiếu đều là Mapped.** Trước khi sửa, `valid_route()` chỉ kiểm `spec.read` có tồn tại và "dùng biểu thức" hay không dựa vào chính nội dung `ReadProof`; nhưng khi phép tính mới chỉ nằm ở WHERE (ví dụ `DATEDIFF(day,Published,Updated)=1`) và mọi cột ở SELECT đều là tham chiếu trực tiếp (`OutputOrigin::Mapped`), **không có trường nào ở tầng output để phát hiện việc cả cây `ReadProof` bị mất hoàn toàn** — một plan bị cắt bỏ proof vẫn có thể trông hợp lệ nếu chỉ nhìn vào danh sách output. Bản vá thêm cờ `RelationPlan.expression_read` (set bởi `computed.rs:105`, là **nơi duy nhất** đặt nó `true` — mọi đường khác trong `relational.rs`/`read.rs`/`set.rs`/`singleton.rs` đặt `false` tường minh, tôi đã tự grep xác nhận không đường nào bỏ sót) và bắt buộc cờ này phải **khớp chính xác** với việc `ReadProof` có tồn tại hay không (`spec.relation...expression_read != scalar.is_some()` → từ chối). Test `where_only_expressions_and_their_route_marker_must_survive_together` kiểm cả ba chiều: thiếu proof bị chặn, cờ sai (cả set thừa lẫn thiếu) đều bị chặn, và một cây biểu thức hợp lệ thuộc đường **cũ** (v1-8) bị gắn nhầm cờ `true` cũng bị chặn — tức không chỉ phát hiện thiếu mà còn phát hiện gắn nhầm.

**2. `671bfef` — thứ tự "lần-gặp-đầu-tiên" của các trường JOIN ẩn bị tính sai.** Trước khi sửa, `verify()` nạp các trường của cạnh JOIN (`rel.joins`) vào tập `fields` đã thấy **trước khi** duyệt qua các output thật của proof — nghĩa là thứ tự "lần gặp đầu" dùng để đối chiếu với `spec.dependencies` (do compiler khai báo) không phản ánh đúng thứ tự logic SELECT/ON/WHERE/ORDER BY thật sự, vì trường JOIN luôn được tính là "gặp trước" bất kể chúng thực sự xuất hiện ở đâu trong câu. Bản vá di chuyển việc đăng ký trường JOIN xuống **sau** vòng lặp xử lý output, và thêm cờ `ordered_inputs` (chỉ bật cho scalar/format-9) buộc `self.spec.dependencies.get(index) == Some(&field)` tại đúng vị trí — tức danh sách phụ thuộc do compiler khai báo phải khớp byte-for-byte thứ tự gặp thật, không chỉ khớp tập hợp. Test mới `scalar_join_order_requires_each_key_and_the_true_order_of_hidden_sources` dùng `corrupt()` để xác nhận cả việc xoá một khóa ORDER BY lẫn đổi loại JOIN đều bị chặn.

Cả hai lỗi đều thuộc dạng "im lặng chấp nhận bằng chứng thiếu/sai thứ tự" — nếu không bắt, một compiler bị lỗi hoặc một plan bị giả mạo có thể đi qua PG mà không bị phát hiện trước BEGIN. Việc tìm ra và sửa cả hai **trước khi merge vào bản ghép** là đúng quy trình phòng thủ nhiều lớp mà dự án đã theo từ G9.7.

## Rủi ro và giới hạn còn lại

1. Không tìm thấy lỗi đúng/sai mới nào khác trong phần code thuộc luồng C kỳ này, ngoài hai lỗi đã nêu ở trên (cả hai đã đóng bằng commit + test trước khi tôi review).
2. `da07ace` giữ giới hạn khối của G9.8 ("một tầng con, tối đa hai khối cùng cấp") áp dụng cả cho format 9 — đây là ranh giới milestone đã công bố (không mở rộng Include sâu hơn), không phải thiếu sót.

## Đã chạy kiểm để xác minh

Worktree riêng `/tmp/g99verify/wt-c-postgres`, `CARGO_TARGET_DIR` cô lập.

```
cargo test --locked --workspace        → 410 passed; 0 failed
cargo clippy --locked --workspace --all-targets -- -D warnings → sạch
cargo fmt --all --check                 → sạch
```

Độc lập biên dịch một harness liên kết trực tiếp `posql-catalog`/`posql-compiler` build từ chính nhánh này, nạp `docs/g9.9/commands.jsonl`: **40/40 lệnh biên dịch thành công với catalog v9**.

## Kết luận

Luồng C tìm và sửa hai lỗi xác minh thật sự trước khi ghép — cả hai đều thuộc loại "chứng cứ thiếu hoặc sai thứ tự có thể lọt qua nếu chỉ nhìn bề mặt output", đúng vai trò "lớp phòng thủ độc lập với compiler" mà C luôn đảm nhiệm từ G9.6. Cả hai đã có test hồi quy xác nhận pass. Không có vấn đề đúng/sai nào còn lại.
