# G8 · Kiểm chứng dữ liệu và kế hoạch PostgreSQL

**CHG-006 · [DATA-08 và PLAN-08 đã đạt](results.md) trên `b5d0933`.** C chịu trách nhiệm DATA-08 và PLAN-08 trong [ma trận G8](acceptance.md). B chốt [quy tắc ORDER BY](order-by.md), D chấm [độ trễ qua TLS](benchmark.md). Kết quả được kiểm trên cùng ứng viên của [G8](../g8.md).

[Review G7](../g7/review.md) trên `e0d6aa4` ghi nhận 4 → 0 nút sắp xếp trên tập một triệu đơn. Trên L vẫn còn Sort ở `middle1000`, số khối trúng bộ đệm tại gốc của `first1000` tăng từ 29 lên 1.510. [Manifest bản thử](../evidence/g7/review-e0d6aa4/manifest.json) ghi rõ chưa chấm tải. Vì vậy cần kiểm cả dữ liệu, cây thực thi và thời gian qua client trên cùng ứng viên.

## C8.1 · Khóa dữ liệu và câu đối chứng

**Môi trường.** Dùng [PG tạm](../../tests/smoke.py) trên loopback và CA riêng như [bộ thử G7](../../tests/g7_pg.py). Ghim `postgres:17-bookworm@sha256:b05ed042e6779f57c6a9b67eb475035c254a7ac8b6dfb1280491aa5bd83da3b8` theo [workflow](../../.github/workflows/g7.yml). Kiểm image ID thực của container, `server_version_num = 170012`, `shared_buffers = 128MB`, `work_mem = 4MB`, `jit = on` và `plan_cache_mode = auto` trước khi đo. Ghi phiên bản đầy đủ, kiến trúc, CPU/cgroup, collation, `random_page_cost`, `default_statistics_target` và `max_parallel_workers_per_gather`. Dừng nếu hai phía khác môi trường. Giữ nguyên mặc định planner, kể cả sắp xếp, chọn cách JOIN và song song.

**Tập M dùng chung với D.** C bổ sung hàm dựng M riêng trong `tests/g7_pg.py`. Giữ nguyên các bộ [Customers G6](../g6/workload.md), [F và L của G7](../g7/workload.md). Tài khoản quản trị chỉ tạo dữ liệu và quan sát. Phiên đọc dùng `posql_reader`, TLS xác minh CA và tên, chỉ có SELECT trên các bảng. Dựng M trên PG mới theo đúng kiểu, độ dài, collation và nullability của G7.

1. Gọi [`fixture(cid, 500000)`](../../tests/g5_load.py). Với mã khách `c` từ 1 đến 500.000, ba cặp (Name, SortKey) đầu là `(NULL, NULL)`, `(Huế, 2)`, `(Đà Nẵng, 1)`. Từ 4 dùng `customer-` nối số thập phân `c` và SortKey bằng `c`.
2. Tạo `public.orders(order_id integer PRIMARY KEY, customer_id integer NOT NULL, is_paid boolean)`. Nạp theo `i = 1..1000000` tăng dần, `customer_id = 1 + (i - 1) / 2` dùng phép chia nguyên. Khi `i % 3` bằng 1, 2, 0 thì Paid lần lượt là true, false, NULL. Chỉ giữ hai B-tree mặc định của hai khóa chính. Kiểm danh sách chỉ mục trong `pg_index`. Chạy `ANALYZE` cả hai bảng sau khi nạp.
3. Kiểm số hàng, miền khóa, đúng hai đơn mỗi khách và mọi đơn đều khớp khách. K1 phải bằng 1.000.000 và K2 sau 500.000 bằng 500.000. Ngừng ghi sau khi nạp. Dùng cùng PG và cùng thống kê trong từng cặp. D dựng lại M bằng cùng hàm trong PG riêng cho bài đo thời gian.

**Bốn trang cố định.** J1 bỏ WHERE. J2 dùng `o.order_id > $2::integer`. Bind `$1` là cỡ trang ở cả hai mẫu dù RPC khai báo `@after` trước. Chạy theo thứ tự trong bảng để kiểm tra việc dùng lại statement. Giữ nguyên mốc khi đổi cỡ từ 256 sang 1.000.

| Nhãn | Mẫu | Mốc sau | Số hàng | OrderId đầu–cuối |
|---|---|---:|---:|---|
| `first256` | J1 | Không có | 256 | 1–256 |
| `first1000` | J1 | Không có | 1.000 | 1–1.000 |
| `middle256` | J2 | 500.000 | 256 | 500.001–500.256 |
| `middle1000` | J2 | 500.000 | 1.000 | 500.001–501.000 |

**Kết quả độc lập.** Với mỗi đơn `i` và khách `c` tính theo công thức trên, so từng hàng theo thứ tự `[i,c,Name,RankKey,Paid]`. RankKey bằng 0 nếu SortKey là NULL, còn lại giữ nguyên. So đúng 2.512 hàng, tương ứng 2.000 mã đơn phân biệt vì chồng lấp. Kiểm kiểu, độ dài, tên và thứ tự năm cột riêng theo [hợp đồng G7](../g7/workload.md). C dùng SQL đối chứng viết tay dưới role đọc và so từng ô với kết quả thật của executor. D tạo kỳ vọng độc lập trong client.

Tính SHA-256 cho mỗi trang ngoài cửa sổ đo, từ các hàng đã giải mã theo thứ tự nhận. Mỗi hàng là một mảng JSON gọn UTF-8, Unicode nguyên dạng, không BOM, không khoảng trắng giữa trường, kết thúc bằng LF kể cả hàng cuối. Trong Python dùng `(json.dumps(row, ensure_ascii=False, separators=(',', ':')) + "\n").encode("utf-8")`. Không kèm metadata. Các giá trị dưới đây tính từ công thức của M, dùng để kiểm chéo hai phiên bản và client.

| Nhãn | Byte | SHA-256 mong đợi |
|---|---:|---|
| `first256` | 8.009 | `e0fe73106609e17a59c923b5d2a314c9966d541d3f8e00c53e998d0c1ad72e48` |
| `first1000` | 33.554 | `6371a8b9d715d52ce942e4f54639794d2484d29e66df337a02b40e76efdbd9f4` |
| `middle256` | 11.861 | `81123456935b2de7b1347c4e98ecb3d5cd8aa9581c49b243067e60e7b95d54d5` |
| `middle1000` | 46.333 | `498e1dc23a75dfa0bdab068b5d9aa868049204ada1e4be01e0d8a292c7407d33` |

**Đồng bộ với B.** Khi B đổi SQL, C sửa riêng hằng `ORDER` trong [sales_load.rs](../../crates/posql-postgres/examples/sales_load.rs) thành `ORDER BY o.order_id ASC LIMIT $1::integer`. Giữ nguyên `ONLY`, JOIN, K1, tham số, năm cột và bộ kiểm độc lập. So J1/J2 với mẫu của B, không nhập compiler vào đối chứng. [pg_load.rs](../../crates/posql-postgres/examples/pg_load.rs) đã sắp theo `customer_id` mặc định. D ghi lại SHA-256 của từng binary và từng câu SQL đối chứng, kể cả khoảng trắng riêng của chúng. `sales_load` tiếp tục đo cả lượt K1 → J1 → J2 trên L trong lịch hồi quy. Phép đo M so hai gateway G7/G8 qua SqlClient TLS, mỗi yêu cầu chỉ đọc một trang ở bảng trên.

## C8.2 · DATA-08 trên phiên đã đọc thành công

| Bộ thử | Phép kiểm bắt buộc |
|---|---|
| Customers ở cả hai hồ sơ | Chạy lại [G6](../../tests/g6_pg.py) gồm TOP hằng và RPC, đổi cỡ, trang rỗng và thay dữ liệu giữa trang. Kiểm chiều tăng, giảm, khóa thưa có INT_MIN và INT_MAX. Với sáu SortKey của [B](order-by.md), yêu cầu dãy Id `[5,1,4,6,3,2]` cho `SortKey ASC, Id DESC` và `[2,3,6,4,1,5]` cho `SortKey DESC, Id ASC`. Thử cả dãy rồi TOP hằng 3 ở từng chiều |
| Sales trên F, L và M | F trả các trang `[10,20]`, `[25,40]`, `[60]` rồi rỗng ở cỡ 2. Đơn 50 không khớp. Thay đổi đã commit theo G7 cho `[21,25]` sau 20. L có 2.501 hàng khớp, 11 hoặc 4 trang kể cả rỗng. Kiểm K1/K2, TOP 0, mốc NULL, khóa biên, Name Unicode, Paid ba trạng thái. Trên M phải khớp đủ bốn trang và bốn mã băm |
| Khóa và catalog | Kiểm [executor](../../crates/posql-postgres/src/lib.rs) bắt đầu giao dịch chỉ đọc, giữ ACCESS SHARE trên ONLY Customers rồi ONLY Orders khi cần, chờ cả khóa và catalog trước SELECT. Tra lại OID mỗi lần. Khóa sắp được tối ưu phải là cột int4 NOT NULL có PK đơn đúng cột. Chèn hàng chỉ ở bảng con để thử ONLY. Truy vấn Customers đơn tiếp tục chạy khi thiếu Orders |
| Thay quyền và schema | Chạy lại 7 ca từ chối G6, 12 thay đổi [G7](../../tests/g7_pg.py) cùng ca sai mapping và metadata. Riêng từng PK, thử bỏ PK nhưng giữ NOT NULL, thay bằng UNIQUE, chuyển sang PK ghép và bỏ NOT NULL sau khi gỡ PK. Khôi phục và kiểm lại sau từng ca. Dùng bảng riêng để tạo PK ghép với một cột phụ NOT NULL, giữ nguyên các cột đã ánh xạ |
| Tái sử dụng | Quan sát [statement trong phiên](../../crates/posql-postgres/src/prepared.rs). Đổi cỡ hoặc mốc cùng dạng giữ nguyên SELECT. Đổi SQL, nguồn hoặc thay từng bảng cùng tên khác OID phải chuẩn bị SELECT mới. Đổi nguồn thay câu catalog. Hai phiên độc lập. Giữ một statement catalog và tối đa một SELECT bảng. Không giữ giá trị bind, hàng hay quyết định quyền. Lỗi hoặc hủy phải bỏ cache |

Thực hiện từng thay đổi catalog từ kết nối quản trị sau khi phiên đọc đã kết thúc giao dịch trước. Trên cùng phiên PG thử lại câu cũ với trang cuối rỗng, TOP 0, truy vấn có hàng và K1 khi có JOIN. Bảng sai phải chặn mọi truy vấn cần nó và probe tương ứng. Không để lọt hàng. D kiểm lỗi 50002 và đóng phiên TDS, mở lại phiên để kiểm phục hồi. Mất Orders chỉ làm hỏng probe của `sales-v2`. Thiếu một ca hoặc sai một ô thì DATA-08 chưa đạt.

## C8.3 · PLAN-08 trên statement thực

Kiểm SHA-256 của `QueryPlan.sql` từ [kỳ vọng G7](../../crates/posql-compiler/src/sales/tests.rs) và [mẫu G8](order-by.md) trước khi giải thích cây. Băm nguyên chuỗi UTF-8, không thêm LF. J1 và J2 ở đây dùng TOP tham số nên đổi cỡ không đổi mã băm.

| Câu | Bản | Byte | SHA-256 mong đợi của SQL do compiler sinh |
|---|---|---:|---|
| J1 | G7 | 301 | `ca08e7c1b5f8988e8369162801bd29e33a8d2af8b3e8c838dcd570f3df2ea6c2` |
| J1 | G8 | 289 | `1341cf42980064913dc8bc8d3e02275610cdc736f26a79ea851f3d9da642bc5b` |
| J2 | G7 | 332 | `86a56daa043ac1b5fcc904b3d225f682f2c7a03cfadabd84447889d00470c0f2` |
| J2 | G8 | 320 | `2a6471e7374f8f30f4c1575d2b38dce7b559bbb8958312fdb4e7472a15506bed` |

1. Mở một phiên TLS mới cho mỗi bản trên M. Dùng compiler và `Session::execute` của đúng bản, theo [phép thử Sales](../../crates/posql-postgres/src/sales.rs). Sau mỗi lần đọc và so dữ liệu, tìm đúng một statement trên chính kết nối đó trong `pg_prepared_statements` bằng SQL thực và danh sách kiểu chính xác `[int4]` hoặc `[int4,int4]`. So tên để chứng minh dùng lại giữa hai cỡ, thay tên khi chuyển J1 sang J2. Ghi số `custom_plans`, `generic_plans` trước và sau mỗi lần kiểm. Giữ đúng thứ tự, không chạy thử thêm trên phiên này.
2. Lấy `quote_ident(name)` từ PG. Ngay sau mỗi trang, chạy `EXPLAIN (ANALYZE, BUFFERS, COSTS OFF, TIMING OFF, FORMAT JSON) EXECUTE` với tên vừa tra và đúng bộ số nguyên đã kiểm. Đây là một lần chạy thêm. Không dựng lại SELECT từ chuỗi mẫu. Không ép dùng index, tắt Sort hay đổi chế độ cache.
3. Đọc gốc `[0].Plan`, đi qua **mọi** phần tử của `Plans` đệ quy. Giữ loại nút, `Actual Rows`, `Actual Loops`, `Rows Removed by Filter`, `Shared Hit Blocks`, `Shared Read Blocks`, các con và phương thức, bộ nhớ sắp xếp nếu có. Đếm mỗi nút có `Node Type` bằng `Sort` hoặc `Incremental Sort` một lần, kể cả nhánh thứ hai, dưới Gather Merge hay khi loops bằng 0. Không nhân theo worker hoặc loops. So hit/read ở gốc theo cặp, không cộng dồn cả cây.
4. **Điều kiện đạt trên M.** Hai bản đủ đúng bốn nhãn, mỗi nhãn một lần, gốc Limit chạy một lần, số hàng đúng từng trang, đúng dữ liệu và tái sử dụng statement. Chỉ ứng viên G8 phải có `sort_nodes = 0` trên từng cây, tức 4/4 trang. Số Sort của G7 là quan sát. Không bắt buộc tên chỉ mục, dạng JOIN hay ngưỡng hit/read. Thiếu cây, thiếu số đo hoặc sai phiên bản thì chưa đủ bằng chứng. Lưu cả lần thất bại trước khi báo mã thoát lỗi.

**Bộ đối chiếu nhỏ.** C mở rộng [bộ đọc cây G6](../../tests/g6_pg.py) vốn chỉ theo con đầu tiên, dùng cùng phép duyệt với G7 và giữ các trường mà bộ cũ đang đọc. Ghi sáu trang Customers ASC ở cỡ 256 và 1.000 theo [pagination.rs](../../crates/posql-postgres/src/pagination.rs) với trang đầu, giữa, cuối. Ghi sáu trang Sales trên L với trang đầu, sau 1.000 và sau 2.501, cùng một cây K1 trả một hàng. Các ca nhỏ phải đúng số hàng và đủ bằng chứng. Báo mọi Sort và bộ đệm, kể cả `middle1000`, cho phép planner chọn Sort trên 2.501 hàng.

**Kiểm bộ chấm.** Dùng cây giả có Sort lồng ở nhánh phải, Incremental Sort dưới Gather Merge, nút có nhiều loops, cây không Sort, trang trùng, thiếu trang, sai số hàng, thiếu trường và băm sai. Thử cả trường hợp G7 có Sort nhưng G8 không có. Thống kê kế hoạch chỉ giải thích cách đọc trên mẫu đã ghim. D đo riêng thời gian trên các phiên đã làm nóng vì PG có thể đổi cách lập kế hoạch sau nhiều lượt.

## C8.4 · Tái hiện và bàn giao

**Chạy lại trên bản ghép.** Hai lệnh Python đầu đã có ở G7. C thêm các tùy chọn `--million` và `--baseline` ở lệnh cuối. Chạy từ gốc checkout G8 sạch. `$lab/g7` là checkout riêng tại `f31d5a7104647da5bb353f3414889f4907f4f028`, `$out` là thư mục mới của lượt chạy. Chuẩn bị image ghim và công cụ theo [quy trình đo](benchmark.md).

```bash
mkdir -p "$out/plans"
python3 tests/g6_pg.py --out "$out/plans/customers.json"
python3 tests/g7_pg.py --out "$out/plans/sales-l.json"
python3 tests/g7_pg.py --million --baseline "$lab/g7" --out "$out/plans"
```

Chế độ mới dùng cùng mã thử Rust chỉ biên dịch với `#[cfg(test)]` trên hai bản. Với G7, tạo bản sao tạm, chỉ thêm ca thử vào module test, kiểm diff giới hạn đúng phần này và ghi băm phần thêm. Giữ nguyên compiler, executor, lockfile và checkout đối chứng. Tách thư mục build. Xác nhận từng ca Rust `ignored` thực sự chạy. Ghi `million-before.json` và `million-after.json` riêng. Không dùng binary thử trong phép đo thời gian.

- **C → D.** Giao bốn JSON đã lọc vào `docs/evidence/g8/<sha>/<run-id>/plans/` kèm SHA nguồn, băm công cụ và kết quả, thông số PG, TLS, kiểm dữ liệu, OID, số lần chuẩn bị, cây và số phiên sau dọn. Xóa tệp tạm chứa EXPLAIN thô. Không lưu SQL, bind, hàng, thông tin kết nối hoặc bí mật. D kiểm bốn mẫu qua hai gateway trước khi đo ở 1 và 10 phiên. Giữ kiểm từng ô khi đo, tắt EXPLAIN và chẩn đoán.
- **C + D.** D bỏ chỉ mục phụ `customers_page` trong [g4.py](../../tests/g4.py), `orders_page` và lệnh dọn tương ứng trong [g7_stall.py](../../tests/g7_stall.py). Giữ bộ 25.000 hàng, điểm đồng bộ ở 850, policy và dọn policy. C chứng minh có chờ khóa thực, đang giữ khóa đúng bảng khi đã phát hàng và bị chặn ghi. Chạy ATTENTION, ngắt kết nối, phiên khác vẫn đọc được. Giữ giới hạn [CAN-07](../g7/acceptance.md) dưới 3 giây khi TLS hợp lệ, tối đa 7 giây khi TLS đường hủy lỗi. Nếu không tái hiện được trạng thái chờ thì dừng và lưu cây.
- **C + A.** Đối chiếu [ngân sách đăng nhập](admission.md) với `pg_stat_activity`, `pg_stat_ssl`, `pg_locks` và bộ đếm mở kết nối. Trước xác thực hoặc khi không lấy được suất phiên, số lần mở PG phục vụ client phải bằng 0. Tách `posql-probe`, kết nối quản trị và socket hủy khỏi số phiên đọc `posql-poc`. Kiểm lỗi kết nối, hết hạn, ngắt giữa đăng nhập và rút phiên. Sau mỗi đường, trong 5 giây phải còn 0 phiên và 0 khóa thử, giữ ngưỡng riêng của ca hủy.

Khi đổi SQL, fixture, bộ chấm hay binary, D ghi lần chạy mới và kiểm lại các cặp trên cùng phiên bản. Giữ G7 làm mốc lab cho đến khi đủ [điều kiện G8](acceptance.md). [Staging](../g4/acceptance.md) tiếp tục mở 0/11.
