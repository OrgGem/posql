<!-- posql-review: source-branch=g98/c-postgres reviewed-commit=0f37ed1670fe7a76056010b070a450c6307ece0c updated=2026-12-31T17:11:32Z -->

# Review `g98/c-postgres` (G9.8 — tải quan hệ và scalar có thứ tự)

## Nền và cách nhánh này ghép

Tách từ `plan/g9.8@a5db713`, cross-merge với A/B/D. Commit riêng của C (tiền tố `refactor(postgres)`/`test(postgres)`/`docs(postgres)`), sau khi loại các merge commit nhận từ B (`cfb2230`, `8ba2160`, `2c7ecf6`):

- `a461c71` refactor(postgres): dùng một hằng duy nhất cho mảng kiểm `ReadProof` và truyền duyệt.
- `6ff7b86` test(postgres): kiểm nguồn dẫn xuất, slot dùng chung và cache-miss ở khối.
- `fb3f552` test(postgres): từ chối tương quan scalar, khoá và chứng minh slot sai.
- `32459da` test(postgres): kiểm cache format 8, trôi schema, COUNT theo phạm vi, hủy và rollback qua TLS.
- `0f37ed1` docs(postgres): commit đang review.

## Luồng dữ liệu luồng C

`CatalogPlan::valid_shape` (`posql-postgres/src/catalog.rs:280-299`) là cổng kiểm đầu tiên trước khi PG tin bất kỳ `BlockPlan` nào do B gửi: khi `spec.blocks` có giá trị, bắt buộc `snapshot.format() == 8` và `blocks::valid_shape(graph, spec, plan)`; khi không, bắt buộc không output nào là `OutputOrigin::Block{..}` — tức một plan không phải format-8-block không được lẫn một output kiểu block nào, và ngược lại. Đây là lớp phòng thủ thứ hai (PG tự kiểm lại độc lập với compiler), đúng tinh thần "C dựng lại phụ thuộc vật lý từ catalog" đã ghi ở kế hoạch.

`catalog/blocks.rs:217` (`project(root)`) trả về cặp `(origins, scoped_counts)` — đúng nơi `Checked.scoped_counts` (comment ở `catalog.rs:308`: "Scalar and CTE counts are not global aggregates of the outer SELECT") được tính cho từng `BlockRole::Count` theo cha, tách biệt khỏi `counts`/`global_count` ở `lib.rs` (chỉ sinh từ `OutputOrigin::Computed{op:Count}`/`CountStar` ở tầng ngoài). `send_rows`/`read_rows` (`lib.rs:398-458`) dùng `counts.iter().chain(scoped_counts)` **chỉ** để kiểm từng giá trị không âm, nhưng chỉ `counts` (không phải `scoped_counts`) điều khiển `at_most_one`/`global_count`/`seen` — tức giới hạn "chỉ một hàng" của COUNT toàn câu cũ không bao giờ bị áp nhầm lên COUNT theo từng cha của Include mới.

`a461c71` thay `128` lặp lại bằng hằng `MAX_NODES` và di chuyển cận kiểm (`!(1..=MAX_NODES).contains(&read.nodes.len())`) lên trước mọi lần truy cập mảng `[false; 128]`/`[0u8; 128]` cố định — khớp chính xác với ghi chú review cũ (`g97/c-postgres@73a98d1`, góp ý về mảng cận cứng 128 phần tử không có kiểm trước).

## Review citation

Hai mục được giải quyết tường minh, trích dẫn đúng SHA review của tôi trong `docs/streams/c-postgres.md@0f37ed1`:

1. **Góp ý 2 của `plan/g9.8@a41478b`** (rủi ro va chạm `scoped_counts` với COUNT toàn câu cũ): C thêm ca `count_routes` ở `32459da` chạy tuần tự `BlockPlan → ScopedPlan → COUNT toàn câu → ScopedPlan → BlockPlan` trên cùng một phiên PG, xác nhận số hàng đúng (6, 6, 1, 6, 6) qua mỗi lần chuyển route, năm lần prepare độc lập, không prepared-statement nào bị dùng nhầm giữa hai cơ chế đếm. Tôi đã tự kiểm thêm — bằng chứng tĩnh ở mức kiểu dữ liệu (xem review `g98/b-compiler`) — rằng va chạm này không thể xảy ra về mặt cấu trúc, không chỉ theo test.
2. **Góp ý 1–2 của `g97/c-postgres@73a98d1`** (cận mảng cứng không kiểm trước, thiếu ca biên 128/129 nút và hai cha chung một con): giải quyết bằng `a461c71` (refactor hằng số + di chuyển cận kiểm) và hai ca mới tại `7075073` trong `catalog/read/tests.rs` cho đúng biên 128/129 nút, sâu 16/17, và hai nút cha khác nhau dùng chung một con.

## Rủi ro và giới hạn còn lại

1. **`LIFE-98` dựa vào quan sát số phiên/khóa còn lại ở cuối fixture (`tests/clients/orm/pg98.py`) để suy ra "không còn phiên, giao dịch hoặc khóa của reader"** — đúng cách làm nhất quán với A/D, nhưng đây vẫn là kiểm gián tiếp qua `pg_locks`/`pg_stat_activity` tại một thời điểm chụp nhanh sau test, không phải một bất biến được chứng minh trong code Rust. Nếu một lỗi hiếm chỉ để sót khóa trong một khoảng thời gian ngắn giữa hai lần chụp, test có thể không bắt được. Không phải lỗi, chỉ là giới hạn cố hữu của kiểu kiểm này.
2. **`fb3f552`/`6ff7b86` kiểm "khoá đủ phân biệt" và "cache-miss" ở khối nhưng chỉ với tối đa hai tầng lồng** (giống giới hạn `self.children.len() == 2` ở `blocks.rs` phía compiler) — khớp đúng giới hạn thiết kế G9.8 (không hỗ trợ Include ba tầng), nên đây không phải thiếu sót mà là biên giới phạm vi milestone, chỉ ghi lại để không nhầm là thiếu test.
3. Không tìm thấy lỗi đúng/sai mới nào trong phần code thuộc luồng C kỳ này.

## Đã chạy kiểm để xác minh

Worktree riêng `/tmp/g98verify/wt-c-postgres`, `CARGO_TARGET_DIR` cô lập.

```
cargo test --locked --workspace        → 380 passed; 0 failed
cargo clippy --locked --workspace --all-targets -- -D warnings → sạch
cargo fmt --all --check                 → sạch
```

(380 so với 371 của A/B — chênh lệch đúng bằng các ca mới `7075073` cho ReadProof 128/129-nút/hai-cha-chung-con cộng `count_routes` ở `32459da`, khớp với mô tả trong docs.)

## Kết luận

Luồng C đóng hai mục nợ còn treo từ hai review trước (một ở kế hoạch G9.8, một bắc cầu từ G9.7) bằng commit cụ thể và test boundary rõ ràng, đồng thời PG tự kiểm lại độc lập cấu trúc `BlockPlan` thay vì tin tưởng compiler. Không có lỗi đúng/sai mới; hai điểm nêu trên là giới hạn đã biết của cách kiểm, không chặn.
