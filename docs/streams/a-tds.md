# Luồng A · TDS và phiên

**Phụ trách** `crates/posql-tds` và phần xác thực, quản lý phiên trong `crates/posql-server`. Người nhận việc ghi tên và mã việc ở mục bàn giao.

**Đầu vào** Bộ client và CA thử nghiệm từ D. Dùng schema và hàng RPC-01 giả lập khi C chưa sẵn sàng.

**Đầu ra** Giao hồ sơ kết nối và loại token cho D, QueryRequest cùng cờ phiên cho B, tín hiệu hủy và vòng đời phiên cho C.

## Hàng đợi

| Việc | Trạng thái | Đầu vào cần có | Đầu ra nghiệm thu | Ca liên quan |
|---|---|---|---|---|
| A0 | Đạt trong lab | Phiên bản client từ D0 để chốt | P1 · Rà soát MIT của mssql-mock-tds, chọn codec TDS và mô tả handshake và lệnh driver tự gửi. Gửi mẫu request cho B | NET-01, NET-02 |
| A1 | Đạt trong lab | A0, D0. Dùng executor giả trước C1 | P1/P4/P5 · PRELOGIN, tokio-native-tls, LOGIN7, SQLBatch, lỗi login, trả metadata và hàng qua driver. Kiểm tra cả gói tin bị phân mảnh | NET-01, NET-02, SEL-01–03, ERR-01 |
| A2 | Đạt trong lab | A1, hợp đồng bind của B2 | RPC theo tên và ID, NULL, token kết thúc, lỗi bind và kiểu không hỗ trợ. Kiểm tra truy vấn tiếp theo trên cùng phiên | RPC-01, RPC-02, REJ-01, REJ-02 |
| A3 | Đạt trong lab | A2, C2 | ATTENTION, deadline, disconnect và dọn trạng thái. Báo cho D phạm vi tái sử dụng phiên đã chứng minh | SES-01, ERR-02 |
| A4 | Đã ghép trong lab, chờ Q-01 và Q-04 | A3, Q-01 với D, hủy PG qua TLS từ C | [Kế hoạch G4](../g4.md) · Chốt hồ sơ client, hủy an toàn và diễn tập dừng nhận phiên | TDS-04, CAN-04, OPS-04 |
| A5 | Đã ghép và kiểm tra trong lab | Fixture B5.1, đồng hồ từ D5.1 | [Kế hoạch G5](../g5.md) · Giảm chi phí trả nhiều hàng, giữ thời gian hàng đầu và hủy | TDS-05, CAN-05, TAIL-05, OPS-05 |
| A6 | Đã nghiệm thu trong lab | Mẫu RPC B6.1 và CA của D | [Kế hoạch G6](../g6.md) · Byte từng trang, lỗi và hủy | TDS-06, CAN-06, REJ-06 |
| A7 | Đã ghép tại `f31d5a7` | D7.1, lệnh S của B, metadata của C | [G7](../g7/results.md) · Trạng thái riêng từng phiên, BITN, hủy khi chờ khóa và ghi TLS | COMPAT-07, SES-07, TYPE-07, CAN-07, OPS-07 |
| A8 | Đạt ADM, PEER, LIFE và CAN trên `b5d0933` | CHG-006, phiên PG của C và client của D | [G8](../g8.md) · Tách giới hạn trước đăng nhập và phiên đã xác thực, kiểm thời hạn, nguồn TCP và dọn phiên | ADM-08, PEER-08, LIFE-08, CAN-08 |
| A81 | Đã kiểm chức năng trên `44854f0` | CHG-007, giao diện log của D/C, bản G8 `b5d0933` | [Tiếp nhận và vận hành](../g8.1/operations.md) · Giữ phiên hiện hữu, kiểm giới hạn, TLS và thời gian ghi | LOG-81, FAIR-81, AUTH-81, TLS-81, PERF-08 |
| A91 | Đã kiểm bản ghép `4271fb7` | [Mẫu thật của Tedious](../g9/baseline.md), hợp đồng B/C | Khởi tạo hồ sơ catalog, RPC có tên, metadata khi trang rỗng | R01, R02, R03 |
| A92.1 · Ngày 1–2 | Đã kiểm Rust và bản ghép | D chốt `BindValue`, B/C chốt kiểu và lỗi | Giao B mẫu RPC theo từng driver, giao D kỳ vọng trên dây | R01–R06 |
| A92.2 · Ngày 3–5 | Đã kiểm Rust và bản ghép | Khai báo và TYPE_INFO từ A92.1 | Giải mã int và nvarchar có kiểu kể cả NULL, kiểm byte và lỗi trước PG | R04 |
| A92.3 · Ngày 6–8 | Đã kiểm Rust và bản ghép | B giao cột kết quả, C giao hàng và lỗi | Đối chiếu COLMETADATA, ROW và token kết thúc với D | R05, R06 |
| A92.4 · Ngày 9–11 | Đã kiểm Rust và bản ghép | B kiểm bản mới, C xác nhận COMMIT | Nạp lại, rút phiên cũ và giao D lịch kiểm tranh chấp | SIGHUP, ATTENTION, SIGTERM |
| A93.1–A93.4 | Đã kiểm Rust và STREAM-93 trong lab | D giao kiểu và mẫu RPC, B giao schema, C giao hàng và lỗi | [Bind, byte TDS và vòng đời phiên](#bàn-giao-g93) | R01–R14 và các nhóm kiểm riêng |
| A94.1–A94.5 | Đã kiểm Rust, RPC và TLS trong lab | D giao core, B giao cột, C giao dạng lỗi | [TDS, RPC, metadata và phiên](#bàn-giao-g94) | [G9.4](../g9.4/acceptance.md) · [BENCH-94](../g9.4/performance.md) |
| A95.1–A95.5 | [Chức năng S6 đạt trong lab](../g9.5/results.md) | [CHG-012](../coordination.md#chg-012) | [TDS và vòng đời lệnh](#bàn-giao-g95) | [G9.5](../g9.5/acceptance.md) · [BENCH-95](../g9.5/comparisons.md) |
| A96.1–A96.5 | Đạt chức năng trên bản ghép `b33ee2c`, BENCH-96 mở | [CHG-013](../coordination.md#chg-013) | [Bind và vòng đời](#bàn-giao-g96) | [G9.6](../g9.6/acceptance.md) · [BENCH-96](../g9.6/performance.md) |
| A97.1–A97.5 | [Đã kiểm trên nhánh A](#bàn-giao-g97) | D97.1 và [48 DbCommand](../g9.7/commands.jsonl) | Lệnh trên dây, metadata, hủy và kết thúc phiên | RPC-97, META-97, LIFE-97 |
| A98.1–A98.5 | [Đã kiểm trên nhánh A](#bàn-giao-g98) | D98.1 và [lệnh EF](../g9.8/commands.jsonl) | Cột theo vị trí, bind, trạng thái cuối | RPC-98, META-98, LIFE-98 |
| A99.1–A99.5 | [Đã kiểm trên nhánh A](#bàn-giao-g99) | D99.1 và B99.1 | Kiểu trên dây, ACK, CI | META-99, RPC-99, LIFE-99 |
| A910.1–A910.5 | [Đã kiểm trên nhánh A](#bàn-giao-g910) | D910.1, B910.1 | Kiểu RPC, phiên và ACK | RPC-910, META-910, LIFE-910 |

Các mã A92.1–A92.4 thuộc G9.2. Có thể chuẩn bị với dữ liệu mẫu trước khi ghép. Xem [điều kiện qua mốc](../plan.md), [hợp đồng](../contracts.md) và [mã ca G1–G3](../acceptance.md). G4 dùng [ma trận nghiệm thu riêng](../g4/acceptance.md).

## Kế hoạch G9.10

`g910/a-tds` · [Giới hạn](../g9.10.md#giới-hạn-kế-hoạch-và-review) · [A910.1–5](../g9.10.md#công-việc-theo-luồng) · [Phụ thuộc](../status.md#đồng-bộ-review-g910) · [v0.17](../contracts.md#v017--chg-017) · [Nền G9.9 đã push](../status.md#đồng-bộ-review-g99).

Nhận bộ lệnh và kiểu từ D, snapshot từ B. Mở format 10 trong posql-server, giữ giới hạn tại posql-tds. Chạy [kiểm giao thức](../g9.10/tds.md) trên SQLBatch và RPC. Giao B thứ tự khai báo, A ghi nhận tham số sau decode để D so độc lập với lệnh ban đầu. Giao C và D số lần vào executor, kết quả hủy, đóng phiên và bằng chứng TLS. Khi có lỗi G7, giữ dấu thời gian trước khi client dọn phiên. Xác nhận drain và quay về v9.

## Bàn giao G9.10

**Sau review · `2eda126`.** Đã ghép test format 11 từ B. Khi SIGTERM đóng cổng, D yêu cầu TCP trả đúng ECONNREFUSED và 503 trên readiness. Vẫn cần đọc tiếp trên phiên đang giữ rồi xác nhận 256 hàng từ G4. Không đổi giới hạn phiên, thời hạn, TLS hoặc giao thức.

**S6 · `d5a6176` → `fa4b6f2`.** [RPC v10](../evidence/g9/fa4b6f2/g9.10/rpc910.json) khớp 116 lệnh, 432 hàng. [v9 trên cùng binary](../evidence/g9/fa4b6f2/g9.10/rpc910v9.json) nhận 37 và từ chối đúng 79. [LIFE](../evidence/g9/fa4b6f2/g9.10/life910.json) có 16 ACK trên dây, 8 sự kiện flush trên bản quan sát, kiểm NOCOUNT, reload, giới hạn, lỗi muộn và drain. [Tedious 4.001 đơn vị](../evidence/g9/fa4b6f2/g9.10/width910.json) gửi PLP đủ 8.002 byte, trả 50001 trước executor và tái sử dụng cùng phiên. Không ngoại suy cho driver khác. Cùng D đối chiếu thời gian đóng phiên G5 khi có SIGTERM và lỗi PG của G7 trong [hồi quy](../g9.10/results.md#hồi-quy).

Nhánh `g910/a-tds` từ `plan/g9.10@dd4dd74`. Đã nhận core D `843cfbd`, catalog và compiler B `398ec52` → `359b86b` → `2c50f7a`, client D `d351a75` và adapter C `fd384f1`. Kết quả dưới đây dùng PostgreSQL 17.12 tạm, TLS cả hai chặng và Rust profile dev. D kiểm lại tại S6 bằng Release và binary quan sát cùng SHA. [Hợp đồng A](../g9.10/tds.md) · [Sổ nhánh](../status.md#đồng-bộ-review-g910).

| Việc | Bằng chứng và điều kiện |
|---|---|
| A910.1 | [RPC-910](../../tests/clients/orm/observe910.py) trên `c750efb` dùng cùng lệnh ở v9 và v10. Mỗi client ORM gửi 29 RPC, 3 SQLBatch, 64 đối số. Dapper và Tedious mỗi bên thêm 6 RPC và 4 SQLBatch cho T910 |
| A910.2 | `f53a54b` bật kiểu scalar cho v10 và giữ giới hạn ở decoder. `a556f59` kiểm 32, 33 và 40 tham số, 32 slot thêm một hằng, khai báo và thứ tự giá trị trên dây khác nhau. Các từ chối 50001 giữ nguyên số lần gọi PG và tái sử dụng được phiên |
| A910.3 | `6d23d06` và `08621b6` kiểm tên, kiểu, văn bản mảng, vị trí từng slot và nguồn hằng 1 của EXISTS trong bộ nhớ. Kiểm rỗng, lặp, NULL, giới hạn 4.000 đơn vị UTF-16, tách gói giữa hai byte, khai báo 8.192 byte và vượt một byte. Không bật quan sát ở binary mặc định |
| A910.4 | [META-910](../../crates/posql-server/src/typed_rpc/orm/collections.rs) kiểm 42 lệnh × 2 trạng thái NOCOUNT, gồm cả tập rỗng, LEFT JOIN, metadata theo ordinal, hai cờ RPC và token cuối. [LIFE-910](../../tests/clients/orm/life910.py) dùng dữ liệu riêng và Tedious trên TLS |
| A910.5 | `6196a5f` bổ sung [test sửa bằng chứng](../../tests/test_a910.py). Hai test Python qua 13 phép thay đổi. Trên hai crate A, fmt và Clippy đủ feature với cảnh báo là lỗi đều đạt, 74 test server và 59 test TDS đạt. Ba test đồng bộ với PG chờ bộ chạy G4 và G7 của D. Job GitHub Actions còn cần bằng chứng riêng |

**Phân biệt số lượt.** V9 nhận 37/116 lệnh, 175 hàng, 79 lần trả 50001. V10 nhận 116/116 lệnh, 432 hàng, gồm 96 lượt ORM và 20 lượt T910. Từng client ORM qua 32/32, 126 hàng, tổng 66 slot PG qua các lệnh. Mỗi bộ T910 qua 10/10, 27 hàng, 62 slot. Các lượt quan sát không cộng thêm vào APP-910. Hai lần kiểm kết thúc với 0 phiên PG.

**Vòng đời phiên.** `bd0545f` thêm LIFE-910. Đã chạy hai binary dev mặc định và có `catalog-lab`, nhận 16 ACK trên dây, khớp 8 sự kiện sau flush của bản lab. Thử hủy và ngắt ở cả lúc đợi khóa lẫn lúc truyền, đủ hai trạng thái NOCOUNT khi hủy. 1.000 hàng và 1 MiB vừa trần đều qua. Hàng thứ 1.001 và một byte vượt trần đều báo lỗi muộn 50002. Từ chối nạp chéo 9/10 cả hai chiều, giữ luồng cũ ở epoch 1 trong khi phiên mới thấy epoch 2 của v10, trả đủ 1.000 hàng khi dừng bằng SIGTERM và còn 0 phiên PG.

**Tái lập trên bản ghép sạch.** Dùng các client đã dựng theo lockfile và giá trị `LAB`, `GW` trỏ tới binary quan sát và Release. Dùng thư mục kết quả mới bên ngoài checkout.

```bash
python3 -B tests/clients/orm/observe910.py --binary "$LAB" --format9 --out "$OUT/rpc910-v9.json"
python3 -B tests/clients/orm/observe910.py --binary "$LAB" --out "$OUT/rpc910.json"
python3 -B tests/clients/orm/life910.py --binary "$GW" --lab "$LAB" --out "$OUT/life910.json"
```

Bàn giao D lịch [hai bước hồi quy](../g9.10/regression.md). Với G7 cần xác định lần đóng phiên đầu tiên, phân biệt lỗi PG và hết hạn phản hồi. Với LOAD-01 giữ riêng độ trễ đợi hàng và ghi TDS. Các test đọc danh sách không kết luận được nguyên nhân của hai phép đo cũ. Giữ hoãn 207 đường, staging mở 0/11.

## Kế hoạch G9.9

`g99/a-tds` · [Giới hạn](../g9.9.md#giới-hạn-kế-hoạch-và-review) · [A99.1–5](../g9.9/tds.md) · [Phụ thuộc và nhánh chỉ đọc](../status.md#đồng-bộ-review-g99) · [Hợp đồng v0.16](../contracts.md#v016--chg-016).

Dựng trước codec ngày và decimal, kiểm byte dấu, p/s, NULL và ordinal. Nhận đường scalar của B rồi chạy R61/R62 và T98.02 cùng bộ mới. Kiểm R69 khác T99.04 và số rộng ngoài miền JS. Giao sự kiện sau flush, đối chiếu một DONE_ATTN với C/D. A1–2 cần job đủ feature trong workflow hiện có và ca lỗi ghi. Báo kết quả CI độc lập với test lab.

## Bàn giao G9.9

**[Kết quả S6 trên `4d7da84`](../g9.9/results.md).** Đã đối chiếu 144 lệnh với 441 hàng, đủ 16 ACK ở hai binary, 8 sự kiện sau flush ở bản lab. Theo dõi ca PRELOGIN khi host bận, mốc đóng phiên G7 và độ trễ chờ hàng của profile tĩnh. Chưa có kết quả Actions trên nhánh triển khai.

Nhánh `g99/a-tds` từ `plan/g9.9@8a3941d`. Nhận D `dff0d84` và `a7069c7`, B `4bc7c8f` đến `8dd9ea4`, C `97f53f6`. Đã kiểm Rust ở `f8eac1f`. Các lần thử dưới đây dùng binary Rust profile `dev`, PostgreSQL 17.12 tạm, luồng TLS trên loopback. D kiểm lại cùng SHA bản ghép và binary Release ở S6 theo [CHG-016](../coordination.md#chg-016).

| Việc | Chứng cứ trên nhánh A |
|---|---|
| A99.1 | `a7ed3fb`, `a76cd5a` mở tường minh format 9 trên cùng đường scalar và reload. [RPC-99](../../tests/clients/orm/observe99.py) với v8 ở `e28847d` đo 120 lệnh, 12 lần vào PG cho R63, 33 hàng và 108 lỗi 50001. Cả ba client giữ phiên sau khi bị từ chối |
| A99.2 | `44eb8cf`, [phát lại bằng Rust](../../crates/posql-server/src/typed_rpc/orm/expressions.rs) ở `f8eac1f`. So byte COLMETADATA, ROW và token cuối trên một phiên, dùng executor giả lập. 40 lệnh × SQLBatch/RPC × NOCOUNT OFF/ON và 20 lượt R61/R62, T98.02 với hai chiều sắp xếp. Bốn RPC ngày hỏng bị chặn, bốn RPC kế tiếp cùng phiên phân biệt đúng thứ tự đối số, giá trị bằng nhau và NULL |
| A99.3 | [Bộ quan sát](../../crates/posql-server/src/orm_lab/expressions.rs) `e28847d` đối chiếu kiểu, precision, scale, thứ tự cột và từng vị trí dùng slot. Trên `4c2c5cb`, 120 lượt ORM trả 345 hàng, 24 lượt T99 trả 96 hàng. So đúng cả hai slot hằng T99.08 và thứ tự điều kiện R68 khác nhau giữa EF với hai client còn lại |
| A99.4 | [LIFE-99](../../tests/clients/orm/life99.py) `3c30fca` đo hai binary có và không có `catalog-lab`. JOIN OrderLines với Products trả 1.000 hàng, lỗi muộn 50002 ở hàng 1.001. Dùng lại bộ chuỗi rộng của LIFE-98 để thử đúng 1 MiB và lệch một byte. Kiểm timeout, reset, từ chối reload từ v9 sang v8, epoch 1 → 2 và SIGTERM khi đang đọc |
| A99.5 | `f8eac1f` đạt fmt, Clippy với cảnh báo thành lỗi và hai bộ Rust của `posql-server`, `posql-tds`. Mặc định đạt 122 test, đủ feature đạt 128. Mỗi lượt còn ba test cần PG/TLS của `tests/g4.py` và `tests/g7_stall.py`, giao D chạy ở REG-99 |

**Số rộng ngoài ma trận.** Sản phẩm 5 bình phương trả hệ số `999999999998000000000001` với scale 4 qua cả hai binary. [Bộ đọc TLS](../../tests/clients/orm/tedious/life99.mjs) dùng BigInt kiểm từng byte. Tedious 18.6.1 qua Number trả `99999999999800000512.0000` thay cho `99999999999800000000.0001`. Không dùng giá trị JS này làm đối chứng. D kiểm thêm decimal .NET.

**Hai điểm review G9.8.** A1 thêm job `rust-all-features` vào [gateway.yml](../../.github/workflows/gateway.yml), đã qua actionlint 1.7.9. Chưa có kết quả GitHub Actions cho nhánh này. A2 tách sự kiện đã flush khỏi yêu cầu hủy PG. Chờ khóa và đang gửi × SQLBatch/RPC × hai trạng thái NOCOUNT tạo 8 ACK trên mỗi binary. Bản lab có đúng 8 sự kiện ghép theo phiên và yêu cầu. Bản thường có 0 sự kiện. Không mất log. Thử riêng khi flush lỗi, hết hạn và ghi dở bằng Rust. Kiểm ngoại tuyến phát hiện 6/6 thay đổi mất hoặc lặp ACK và 3/3 thay đổi vai trò slot, thứ tự metadata, kiểu trên dây.

Chạy lại với client đã build, `labgw` bật `catalog-lab`, `gw` là binary mặc định và `out` là thư mục trống. D đối chiếu SHA, trạng thái CI thực tế và quay lui bằng cặp binary và catalog v8. Giữ PERF-08 cùng 207 đường ở trạng thái hoãn. Staging mở 0/11.

```bash
cargo test --locked --offline -p posql-server -p posql-tds --all-targets
cargo test --locked --offline -p posql-server -p posql-tds --all-targets --all-features
python3 -B tests/clients/orm/observe99.py --binary "$labgw" --format8 --out "$out/rpc99v8.json"
python3 -B tests/clients/orm/observe99.py --binary "$labgw" --out "$out/rpc99.json"
python3 -B tests/clients/orm/life99.py --binary "$gw" --lab "$labgw" --out "$out/life99.json"
```

## Kế hoạch G9.8

`g98/a-tds` · [Giới hạn](../g9.8.md#giới-hạn-kế-hoạch-và-review) · [A98.1–5](../g9.8.md#công-việc-theo-luồng) · [CHG-015](../coordination.md#chg-015) · [Nghiệm thu](../g9.8/acceptance.md) · [Sổ nhánh](../status.md#đồng-bộ-review-g98). [Kết quả trên nhánh A](#bàn-giao-g98).

Trước khi bật v8, so lệnh giải mã với DbCommand và ghi nhận RPC thực tế cho từng driver. Giao B tên, vị trí, kiểu và miền giá trị từng slot, đặc biệt R58/59/62. Kiểm byte COLMETADATA, ROW, DONE khi tên trùng, trang rỗng và phía phải thiếu bản ghi. Quan sát số hàng trước ORM trong bản lab. Không ghi giá trị ứng dụng vào log Release.

Đối chiếu với C khi hủy giữa nhóm hoặc mất kết nối. Giao D trạng thái phiên, số hàng, lỗi, tiến độ từng client và kiểm quay lui v7.

## Bàn giao G9.8

**Phạm vi.** Luồng `g98/a-tds` từ `plan/g9.8@a5db713`. Nhận core D `d3aed8d`, snapshot B `412b079`, ứng dụng D `9e025f3`, xác minh PG C `d829c87` và compiler B đến `cfb2230`. Kết quả dưới đây thuộc nhánh A, binary Rust ở profile `dev` trong lab. D kiểm lại trên [bản ghép](../status.md#bàn-giao-g98) với binary Release, khôi phục bằng binary G9.7 đã ghim và lưu hồ sơ S6.

| Việc | Đầu ra và phép kiểm |
|---|---|
| A98.1 | `fc33af0`, `97de034`. Format 8 nhận bind có kiểu, `SET NOCOUNT` và reload tường minh. [Bộ quan sát](../../tests/clients/orm/observe98.py) trên v7 kiểm 96 RPC của ba client, 12 lần vào PG, 84 lỗi 50001, 33 hàng. Mỗi client chỉ thành công R61.01–04 |
| A98.2 | `bd6f5ec`, `bf7134e`. [Phát lại lệnh qua TDS](../../crates/posql-server/src/typed_rpc/orm/graphs.rs) với executor giả dùng hàng đã ghim. 32 ca × SQLBatch/RPC × NOCOUNT OFF/ON. So đúng byte của 128 phản hồi, 424 hàng, hai hoặc ba cột Id, tên và thứ tự khi rỗng, bit false, NULL, DONE_COUNT theo hàng phẳng và chuỗi token cuối RPC |
| A98.3 | `674d523`, `1056ca3`. Đảo khai báo RPC, giữ `@floor → $1`, `@n → $2` của R59. Với R58 cùng slot cho OFFSET và FETCH, bốn cận NULL, −1, 0, 1.001 đều bị chặn trước PG. Sau mỗi lỗi, thử cận 2 trên cùng phiên. R62 có một slot hằng 1 trước `@n` |
| A98.4 | `9eb1e48`, `ae66f5b`. [LIFE-98](../../tests/clients/orm/life98.py) dùng [Tedious qua TLS](../../tests/clients/orm/tedious/life98.mjs) với PG tạm. Kiểm chờ khóa Orders, hết hạn, ATTENTION và reset TCP. Kiểm một khách có 1.000/1.001 đơn, JOIN rộng với 1 MiB − 1, đúng 1 MiB và 1 MiB + 1 byte ROW. Quá trần trả 50002, không DONE thành công, đóng phiên |
| A98.5 | Khi còn khóa Customers và Orders, từ chối ba reload gồm v7, đổi cột và sai chính sách, công bố hai lần ở v8. Phiên cũ hoàn tất nhóm sau reload, phiên mới đọc được cột bổ sung. SIGTERM riêng cho phép trả đủ nhóm rồi thoát. Sau mỗi ca không còn phiên, giao dịch hoặc khóa của reader |

**Đối chiếu ở `a7aa955`.** [Observer](../../crates/posql-server/src/orm_lab.rs) chỉ biên dịch với `catalog-lab` và chỉ so sánh khi bật `POSQL_PROFILE=1` cùng `POSQL_LAB_ORM` trong lab tuần tự. Không ghi SQL, tên hoặc giá trị bind, nội dung hàng vào log. Ở v8 kiểm 96 lệnh ứng dụng và 22 lệnh T98 gồm 18 lượt SQL-98 cộng hai chiều khóa nullable trên cả hai driver. Tổng 102 RPC, 16 SQLBatch, 132 tham số trên dây, 164 slot PG và 418 hàng. So lệnh trước compiler, vị trí slot và vai trò sau phân giải, từng ô theo thứ tự khi chuyển cho bộ ghi TDS, rồi so số hàng với kết quả thực gửi. Cả ba client nhận đúng 106 hàng ứng dụng mỗi client trước khi gom.

**Hủy trên dây.** Tedious có thể báo `ECONNRESET` khi phiên đóng và không phát sự kiện DONE cho ứng dụng. Client thử đọc riêng phần phản hồi sau đăng nhập tại đầu nhận TLS, ghép theo độ dài gói, kiểm các hàng trọn vẹn và đúng một DONE với cờ ATTN, số lệnh và số hàng bằng 0. Kiểm cả khi chưa có hàng vì chờ khóa và sau khi ứng dụng đã thấy hàng đầu trong nhóm. Số hàng tới đầu nhận có thể lớn hơn số đã giao cho ứng dụng. Không lưu byte phản hồi vào báo cáo.

**COMPOSE-98 và REJ-98.** `58073fb`, `1d3b611`, `19615d9`. [Một phiên Tedious](../../tests/clients/orm/compose98.py) dùng catalog đổi ID, tên logic và vật lý cùng dữ liệu khác. Sáu phép đối chứng PG riêng, đủ 80 yêu cầu, 34 lỗi 50001 với bộ đếm executor đứng yên và 34 lệnh hợp lệ ngay sau lỗi. Để kiểm 32/33 tham số, dùng hai danh sách IN, tránh chạm trần độ sâu của chuỗi AND trước. T98.05 theo ItemNo giảm dần chọn số lượng 2 cho đơn 101. B và C kiểm riêng ngân sách cấu trúc Rust.

**Kiểm báo cáo ngoại tuyến.** Trên bốn tệp kết quả của nhánh A, các hàm `verify(report)` đã phát hiện 52/52 thay đổi thử riêng trong bộ nhớ. Gồm 8 ở RPC v7, 17 ở RPC v8, 10 ở COMPOSE và 17 ở LIFE. Đã thử sai SHA nguồn, phiên, loại gói, vai trò slot, số hàng, giá trị, metadata, token kết thúc và trạng thái hủy. D đối chiếu thêm SHA commit và binary khi ghép bằng chứng.

**Chạy lại.** Sau khi dựng client, `labgw` có feature `catalog-lab`, `gw` không bật feature này, `out` là thư mục trống. TDS và server đạt 117 test mặc định, 121 test với mọi feature. Ba ca cần đồng bộ PG chạy theo harness G4/G7 riêng. Fmt và Clippy với cảnh báo thành lỗi đều đạt ở hai crate.

```bash
cargo test --locked -p posql-server -p posql-tds --all-features
python3 -B tests/clients/orm/observe98.py --binary "$labgw" --format7 --out "$out/rpc98-v7.json"
python3 -B tests/clients/orm/observe98.py --binary "$labgw" --out "$out/rpc98.json"
python3 -B tests/clients/orm/compose98.py --binary "$gw" --out "$out/compose98.json"
python3 -B tests/clients/orm/life98.py --binary "$gw" --out "$out/life98.json"
```

## Bàn giao G9.7

**Đối chiếu ở S6.** `f92fdbb` kiểm SQL đã giải mã cho cả Dapper và Tedious theo `commands97.json`, nhận ứng dụng thử D `be3d3b0` qua `a2c40e5`. Trên bản tích hợp `226528c`, 142 RPC + 2 SQLBatch trên mỗi format đều khớp. Có 64/144 lần vào PG ở v6, 144/144 ở v7. D kiểm riêng 58 request biên qua TDS, gồm 22 lỗi 50001 và 22 câu phục hồi ngay sau lỗi. Theo dõi [bản ghép](../status.md#bàn-giao-g97) khi nhận review mới.

**Đã triển khai ở nhánh `g97/a-tds` từ `plan/g9.7@5c7e8be`.** [Giới hạn](../g9.7.md#giới-hạn-kế-hoạch-và-review) · [CHG-014](../coordination.md#chg-014) · [ADR 0013](../decisions/0013-g97.md) · [Tiêu chí](../g9.7/acceptance.md) · [Sổ nhánh](../status.md#đồng-bộ-review-g97). Nhận core D `b66ad4a`, snapshot B `db55bc7`, ứng dụng D `b9623a8`, PostgreSQL C đến `b66666f` và compiler B đến `58f04c8`. D kiểm lại trên SHA bản ghép và lưu hồ sơ chung. Ba lượt dưới đây là kết quả riêng từng bước của A.

| Việc | Bàn giao và bằng chứng ở nhánh A |
|---|---|
| A97.1 | `ab5cb1e` đưa format 7 vào nhánh bind có kiểu và reload. Giữ SQLBatch, RPC và NOCOUNT theo kết nối. Hai profile tĩnh và format 1–6 giữ đường cũ |
| A97.2 | `9b300ab` và `dbe5694`. [So trước và sau compile](../../crates/posql-server/src/orm_lab.rs) bằng [ba client qua TLS](../../tests/clients/orm/observe97.py), kể cả 50001. Ở S0 trên v6, EF qua 18/48, Dapper 23/48, Tedious 23/48. Xác nhận 64 lần vào executor PG và 80 lần từ chối |
| A97.3 | `ff24cdb`. [Bộ kiểm byte](../../crates/posql-server/src/typed_rpc/orm.rs) phát lại 48 DbCommand × hai lượt NOCOUNT ON/OFF trong một phiên. Đổi cờ RPC_NOMETADATA và đảo thứ tự trên dây. So COLMETADATA, ROW và chuỗi DONE của 222 hàng từ đáp án ghim với executor giả, phân biệt bit false, số đếm 0, tên rỗng, ô NULL và không hàng. Thử bind lỗi rồi lệnh tốt cùng phiên |
| A97.4 | `798082a`. [LIFE-97 và TEXT-97](../../tests/clients/orm/life97.py) dùng [Tedious thật](../../tests/clients/orm/tedious/life97.mjs), TLS hai chặng và PG 17.12. Ở bước S2, thử 19 ca tiền tố gồm sát 50/51 đơn vị UTF-16, mẫu lặp và dùng lẫn phép bằng. Chờ khóa rồi hủy, ngắt TCP hoặc hết hạn. Giữ luồng trả trang JOIN sau khi đọc hàng đầu, kiểm khóa hai bảng trong PG và thử tiếp tục, hủy khi reload và ngắt khi tắt dịch vụ. Biên 1.000/1.001 hàng và 1 MiB ROW, không có DONE thành công cho tập thiếu |
| A97.5 | Xác minh ba lần từ chối reload (đổi format, chính sách sai hoặc bị gỡ), hai lần công bố hợp lệ rồi khởi động lại với v6. Lệnh tiền tố bị từ chối ở v6, phép bằng trả đúng hai khách, hết phiên PG |

**Kết quả ở `ff24cdb`.** Qua TLS trên format 7, cả ba client trả đúng 144/144 lần đọc mới với 371 slot PG (EF 131, Dapper 120 và Tedious 120). Hai crate server và TDS đạt 115 test thường và 118 khi bật mọi feature, fmt và Clippy đều đạt. Ba test cần đồng bộ PostgreSQL thuộc bộ `g4.py` và `g7_stall.py` do D gọi riêng. Trình kiểm ngoại tuyến phát hiện 18 thay đổi giả lập trong ba hồ sơ v6, v7 và LIFE-97 gồm sai thứ tự, kiểu, mã ca, phiên, số lần reload và kết thúc sai sau lỗi.

**Phạm vi quan sát.** Mỗi catalog được kiểm bằng 144 lệnh gồm 142 RPC và 2 SQLBatch. Hai client SqlClient dùng SQLBatch cho danh sách rỗng. Tedious dùng RPC cả khi không có tham số. Đã đối chiếu 265 tham số, gồm EF 93, Dapper 86 và Tedious 86. Theo dõi riêng tên, thứ tự, kiểu khai báo, giá trị, TYPE_INFO, vị trí slot PG và vai trò biến đổi tiền tố, EXISTS, đếm, phân trang. Mỗi client dùng một phiên. Bộ so sánh tuần tự `POSQL_LAB_ORM` chỉ có trong build `catalog-lab` và cần `POSQL_PROFILE=1`. Không bật quan sát này trên dịch vụ thật. Log gateway không ghi tên tham số, SQL hoặc dữ liệu.

**Tái lập.** Từ gốc checkout sạch, sau khi dựng hai binary và ba client, dùng lệnh sau với thư mục kết quả mới. `labgw` là binary bật `catalog-lab`, `gw` là Release thông thường.

```bash
cargo test --locked -p posql-server -p posql-tds --all-features
python3 -B tests/clients/orm/observe97.py --binary "$labgw" --format6 --out "$out/rpc97-v6.json"
python3 -B tests/clients/orm/observe97.py --binary "$labgw" --out "$out/rpc97.json"
python3 -B tests/clients/orm/life97.py --binary "$gw" --out "$out/life97.json"
```

**Review.** [Phản hồi G9.6](https://github.com/OrgGem/posql/blob/9b1a219beaf4422329770101793f1e2dd2299d63/REVIEW.md) đúng `b8dbf0a` đã xác nhận cách tách quan sát lab và thử hủy thật qua TLS. Không có mục chặn. Tiếp tục theo dõi `review/g97/a-tds` chỉ đọc. Chưa kiểm ứng dụng thật hay đối chiếu SQL Server. Hoãn 207 đường và giữ staging 0/11.

## Bàn giao G9.6

**Kết quả A trên bản ghép `b33ee2c` ngày 28-12-2026.** Đã kiểm qua TLS 96 RPC với 236 tham số, 248 slot PostgreSQL, 329 ca hợp lệ và 199 lỗi 50001 trước PG. STREAM, reload và hủy khi còn kết quả đều đạt. D lưu `rpc96.json`, `guards96.json`, `stream96.json`, `reload96.json` và `overlap96.json` ở `docs/evidence/g9/b33ee2c/g9.6/` trên nhánh tích hợp. A giữ kiểm tra metadata khi trang rỗng, theo dõi thời điểm hàng đầu và DONE của R36 trên Tedious một phiên. Hai lần chẩn đoán không cho phép quy nguyên nhân cho TLS.

**Đã khôi phục luồng A.** Nhánh `g96/a-tds` từ `plan/g9.6@1d0960a` nhận core D `a509cda3` và format B `775532c7`. Commit ghép `8e65ece5` nhận compiler đến `3710ec4a` để chạy 12 dạng SQL do EF sinh trong G9.6. [Giới hạn](../g9.6.md#giới-hạn-kế-hoạch-và-review) · [ADR 0012](../decisions/0012-g96.md) · [Sổ review](../status.md#đồng-bộ-review-g96).

**Kiểm lại sau khôi phục.** Trên nhánh A, fmt và Clippy đạt. Hai crate server và TDS đạt 113 test mặc định và 114 test khi bật mọi feature. Ba test có khóa đồng bộ cần fixture của `tests/g4.py` và `tests/g7_stall.py`. Đã kiểm cú pháp các tệp lab, kiểm ngoại tuyến danh mục 96 RPC, 236 tham số INTN, 248 slot PG và 528 lượt kiểm biên. Kết quả qua TLS và PostgreSQL đã được D ghi lại ở bản ghép. Dữ liệu mẫu chưa chứng minh tương thích với SQL Server hay ứng dụng sản xuất. Tiếp tục hoãn PERF-08 và 207 đường. Staging mở 0/11.

**Đối chiếu [review A](https://github.com/OrgGem/posql/blob/ddfa01113b20d5294a368089225e3c9d0df1d4f4/REVIEW.md) trên `dbffbc6d`.** Hai điểm cần kiểm khi ghép đã có cơ chế riêng.

- [Khai báo và chỗ gọi `paging_lab`](../../crates/posql-server/src/main.rs) cùng yêu cầu `#[cfg(feature = "catalog-lab")]`. [Cargo](../../crates/posql-server/Cargo.toml) không bật feature này mặc định. Để đối chiếu giá trị phải dùng bản lab, RPC, `POSQL_PROFILE=1` và `POSQL_LAB_PAGING`. Khi đo BENCH-96, [bộ chạy](../../tests/performance/lab.py) gọi [gateway](../../tests/load.py) với `profile=None` mặc định và [lọc biến môi trường](../../tests/smoke.py) có tiền tố `POSQL_`. D giữ riêng hai binary và băm chúng trước khi chạy.
- [META-96](../../crates/posql-server/src/typed_rpc/paging.rs) kiểm 12 dạng SQL × 8 tổ hợp trên executor giả. Phần vòng đời kiểm tình huống thực qua TLS bằng truy vấn riêng. [Reload](../../tests/clients/orm/reload.py) ngắt trang khi đợi khóa. [STREAM-96](../../tests/clients/orm/stream95.py) chờ PG chạy GROUP BY rồi hủy trước khi nhận hàng. [LIVE-96](../../tests/clients/orm/overlap92.py) dừng sau hàng đầu của [trang NOT EXISTS](../../tests/clients/orm/tedious/overlap92.mjs), xác minh còn giao dịch và hai khóa, rồi xen nạp lại hoặc dừng dịch vụ. Các ca này cần đủ cú pháp đến S4. Chỉ kết luận sau khi [kiểm lại báo cáo](../../tests/clients/orm/verify_a96.py) của cùng ứng viên.

| Đầu ra | Nội dung đã khôi phục và điều kiện kiểm trên bản ghép |
|---|---|
| A96.1 · `42cf7e17` | [Server](../../crates/posql-server/src/main.rs) nhận v6 với decoder vô hướng của v3, giữ NOCOUNT theo phiên. [Vector INTN](../../crates/posql-tds/src/rpc/tests/v3.rs) kiểm đảo thứ tự, hai tên có cùng giá trị, biên int32 và cắt thiếu byte. Tedious được phép bỏ `@params` nếu chỉ truyền `@statement`. B vẫn từ chối tên chưa bind trong SQL. |
| A96.2 · `42cf7e17`, `f4460e8b` | [RPC-96](../../tests/clients/orm/observe96.py) đòi 96 request và 236 tham số INTN `0x26` rộng bốn byte, EF Core 76, Dapper 80 và Tedious 80. [Bộ đối chiếu Rust](../../crates/posql-server/src/paging_lab.rs) kiểm thứ tự tên, giá trị đã giải mã và 248 slot PG, gồm 12 hằng `1` của R41. Bốn ca .02 của EF gộp skip và take. R36.03 giữ `@n` và `@p` dù cùng bằng 9. R42 dùng lại slot mã đơn. Tên và giá trị nằm trong fixture lab. Log chỉ ghi trạng thái khớp, chỉ số và cờ. |
| A96.3 · `090b336e` | [Kiểm byte TDS](../../crates/posql-server/src/typed_rpc/paging.rs) trên 12 lệnh EF × RPC hoặc SQLBatch × NOCOUNT bật hoặc tắt × có hàng hoặc rỗng. So COLMETADATA, ROW, DONE, DONEINPROC, RETURNSTATUS và DONEPROC với byte tự dựng. Chỉ R36.OrderId, R37.PriorId, R38.PaymentId, R39.Orders và R40.PreviousOrderId cho phép NULL. Phân biệt một hàng NULL với tập rỗng. Mười RPC sai đối số trả 50001 trước executor giả, RPC hợp lệ tiếp theo vẫn chạy. Sai chiều dài khung đóng kết nối. |
| A96.2–3 · `f4460e8b` | [LIMIT-96](../../tests/clients/orm/guards96.py) qua Tedious trên sáu dạng truy vấn. Đạt 329 lệnh hợp lệ và 199 lỗi 50001. Kiểm bộ đếm, một phiên PG rảnh và không giữ khóa sau từng lệnh. Kiểm phục hồi cùng phiên ngay sau mỗi lần từ chối. Bốn lượt ngoài ma trận dùng nguyên lệnh và đối số EF R40 qua Tedious. |
| A96.4 · `4f8f395a` | [LIVE-96](../../tests/clients/orm/reload.py) kiểm 17 lần từ chối, kể cả hạ về v5, nâng lên v7 hoặc đổi cạnh. Tám lần thay đổi schema hay quyền PG phải làm readiness trả 503 và phục hồi. [Giữ trang đang đọc](../../tests/clients/orm/overlap92.py) sau hàng đầu. Nạp lại cùng tệp, tệp lỗi và đồ thị khác phải giữ nguyên epoch. Thêm hoặc đổi nhãn chỉ tác động phiên mới. Hai lượt cũ cần hoàn tất đủ 1.000 hàng × 16 cột. Bốn ca hủy hoặc mất kết nối giữa trang trong SIGHUP và SIGTERM không được phát DONE thành công. |
| A96.4–5 · `4f8f395a` | [STREAM-96](../../tests/clients/orm/stream96.py) đạt 16 lần đọc thành công, 2.668 hàng, gồm bảy lần đọc trên phiên kiểm soát. Kiểm TOP 0, TOP 1.000, trang 1.000 hàng đọc chậm, trang cuối một hàng và trang rỗng. Bốn lỗi 50002 đóng phiên tương ứng với vượt trần hàng khi không phân trang, vượt 1 MiB một byte, lỗi trước hàng đầu hoặc sau 999 hàng. Dùng ATTENTION hủy GROUP BY đang thực thi. Xác minh dọn hết phiên PG. Đối chiếu 16 sự kiện chẩn đoán theo phiên và số request với thời gian tới hàng đầu và hoàn tất. |

**Chạy lại từ gốc bản tích hợp sạch** sau khi build các client của D. Đặt `GW` trỏ đến bản Release thông thường, `LAB_GW` đến bản bật feature `posql-server/catalog-lab`. Chỉ [bộ quan sát](../../tests/clients/orm/observe96.py) cấp `POSQL_LAB_PAGING` và chạy tuần tự. Khi đo BENCH-96, dùng bản thường, tắt cả `POSQL_PROFILE` và `POSQL_LAB_PAGING`.

```bash
set -eu
unset POSQL_PROFILE POSQL_LAB_PAGING
lab=tests/clients/orm
out=$(mktemp -d)
cargo fmt -p posql-server -p posql-tds -- --check
cargo clippy --locked -p posql-server -p posql-tds --all-targets --all-features -- -D warnings
cargo test --locked -p posql-server -p posql-tds
cargo test --locked -p posql-server -p posql-tds --all-features
python3 -B "$lab/observe96.py" --binary "$LAB_GW" --out "$out/rpc96.json"
python3 -B "$lab/guards96.py" --binary "$GW" --out "$out/guards96.json"
python3 -B "$lab/stream96.py" --binary "$GW" --out "$out/stream96.json"
python3 -B "$lab/reload.py" --binary "$GW" --format6 --out "$out/reload96.json"
python3 -B "$lab/overlap92.py" --binary "$GW" --format6 --out "$out/overlap96.json"
PYTHONPATH="$lab" python3 -B -c 'import sys, verify_a96 as v
from pathlib import Path
v.check(Path(sys.argv[1]))' "$out"
```

[Kiểm ngoại tuyến](../../tests/clients/orm/verify_a96.py) yêu cầu cùng SHA nguồn cho năm hồ sơ, cùng gateway cho bốn hồ sơ thường và kiểm riêng RPC trên bản lab. Chạy lại `stream95.py` để kiểm hàm dùng chung với G9.6. Bước quay lui rút phiên v6 trước khi khởi động binary G9.5 với v5.

## Bàn giao G9.5

**[Chức năng S6 đạt trong lab](../g9.5/results.md) tại `g95/integration@7aa2d04`.** Nhánh `g95/a-tds@2510ca1`. A đã kiểm 112 RPC gồm 96 lượt R27–R34 và 16 lượt CTE trên bản quan sát. Bản Release qua TLS trả đủ 18 lượt đọc với 4.670 hàng. Cả năm ca lỗi đều trả 50002 và đóng phiên lỗi. Đã kiểm hủy CTE, nạp lại và rút phiên trước khi quay về G9.4.

**[BENCH-95 chưa nghiệm thu](../g9.5/comparisons.md).** A nhận từ D các cặp cần điều tra, đối chiếu thời gian tới hàng đầu của Dapper và Tedious với thời gian chờ hàng và ghi TLS. Phối hợp C kiểm dọn phiên khi hủy. Giữ chẩn đoán tách khỏi lượt chấm. Tiếp tục hoãn 207 đường PERF-08. Staging mở 0/11.

[Giới hạn](../g9.5.md#giới-hạn-kế-hoạch-và-review) · [ADR 0011](../decisions/0011-g95.md) · [Chuyển bước](../g9.5.md#trình-tự-ghép) · [Sổ review](../status.md#đồng-bộ-review-g95).

**Kiểm riêng trước khi ghép.** A dùng bản debug `4ae74f6`, PG 17.12 và TLS hai chặng trên loopback.

| Phần việc | Kết quả và điều kiện bàn giao |
|---|---|
| A95.1 · BASE-95, LIMIT-95 | [Máy chủ Rust](../../crates/posql-server/src/main.rs) nhận v5, giữ decoder vô hướng của v3. B nhận danh sách bind kiểu tường minh. SIGHUP chỉ bật khi cấu hình cho phép. Kiểm 128 KiB và thêm một byte ở cả tầng khung TDS lẫn thân RPC. Tầng khung tính cả ALL_HEADERS. Khung sai độ dài đóng phiên. |
| A95.2 · META-95 | [Vector Rust độc lập](../../crates/posql-server/src/typed_rpc/scoped.rs) qua request thật trong bộ nhớ và executor giả kiểm 60 phản hồi R27–R34, T1/T2. Đối chiếu byte COLMETADATA, ROW, DONE, DONEINPROC, RETURNSTATUS, DONEPROC, NOCOUNT bật và tắt. Kiểm nhãn, NULL, COUNT bằng 0, kiểu và thứ tự slot PG. Sáu RPC sai đối số trả 50001, không gọi executor. Cùng phiên nhận RPC hợp lệ tiếp theo. |
| A95.2 · RPC thật | [Bộ quan sát lab](../../tests/clients/orm/observe95.py) kiểm đủ 96 RPC nghiệp vụ và 16 RPC CTE. EF Core LINQ 32 và Dapper 40 qua SqlClient bật RPC_NOMETADATA. Tedious 40 lần đều tắt cờ này. Máy chủ luôn trả metadata mới, NOCOUNT tắt trong cả 112 lượt. Client kiểm tên và giá trị tham số theo mẫu. Codec xác nhận đối số thứ nhất là INTN `0x26`, bốn byte. Máy chủ kiểm số slot của kế hoạch, kể cả hằng 1 trong EXISTS. Không ghi SQL, tên hoặc giá trị vào log. |
| A95.3 · EXT-95, CTE-95 | [Mở rộng catalog](../../tests/clients/orm/extend95.py) cùng một binary. Sáu bảng chạy 396 ca, thêm bảng 70 và FK rồi khởi động lại đạt 420 ca và 16 CTE. JOIN hai chiều hoạt động khi có cạnh, bị chặn khi chỉ bỏ cạnh dù còn bảng và FK thật. Kiểm T1/T2 với tám SQLBatch, lặp khi định danh vật lý có dấu chấm, khoảng trắng, dấu trích dẫn. Đổi tên logic bảng, cột và ID kèm FK mới vẫn đọc R33/R34. |
| A95.4 · STREAM-95 | [Tedious qua TLS](../../tests/clients/orm/stream95.py) nhận 18 phản hồi thành công, 4.670 hàng, gồm tám lượt JOIN trên cùng phiên độc lập. Xác minh 1.000 hàng scalar tốn 10.000 byte ROW, CTE 8.000 byte. Cả hai vượt 1.000, phép chiếu rộng vượt 1 MiB một byte và lỗi scalar nhiều dòng tại đầu hoặc sau 999 hàng đều trả 50002. Năm phiên lỗi đóng, bỏ hàng dở, không phát DONE thành công. C thu hồi giao dịch và khóa. |
| A95.4 · LIVE-95 | [Nạp lại](../../tests/clients/orm/reload.py) từ chối 16 trường hợp, gồm đổi format, role, cạnh FK và timeout. Tám thay đổi tại PG làm readiness chuyển 503 rồi phục hồi, kể cả xóa FK hoặc thu hồi quyền trên Shipments khi Orders rỗng. [Giữ reader cũ](../../tests/clients/orm/overlap92.py) với NOT EXISTS, hai khóa bảng, 1.000 hàng và 16 cột. Thêm, đổi tên cột chỉ tác động phiên mới. Đã kiểm ATTENTION, mất kết nối khi đợi khóa và đang truyền dưới SIGHUP hoặc SIGTERM. Khi hủy GROUP BY trong CTE, PG đang thực thi trên 500.000 hàng bổ sung, không còn phiên sau dọn. |
| A95.4 · BACK-95 | [Quay lui](../../tests/clients/orm/back95.py) trên hai database lab. Ngừng nhận phiên mới, readiness 503 trong lúc đợi hoàn tất. G9.4 từ chối v5, sau đó đọc 324 ca trên v4. Băm dữ liệu, OID và thời điểm khởi động PG không đổi qua cả bốn lần kiểm ở từng database, kể cả bảng Shipments. |
| A95.5 · BENCH-95 | A kiểm riêng thời gian khởi tạo tám phiên và 18 sự kiện hoàn thành, ghép theo cặp phiên và yêu cầu. Tách `tds_tls_us` trong `setup_us`, `decode_us`, `compile_us`, `first_us`, `encode_us`, `write_us` và `row_wait_us`. Hai ứng dụng quan sát được hàng đầu là Dapper và Tedious. Giữ tắt `POSQL_PROFILE` và feature `catalog-lab` khi D chạy lịch chấm. Điều tra riêng các mã nhiễu với B và C. |

**Kiểm lại** trên checkout sạch có các ứng dụng thử đã build và image PostgreSQL lab. Cần đặt `G94_GATEWAY` trỏ đến bản G9.4 đã lưu tại `4183949` theo [SHA-256](../g9.4/verify.py). Chỉ client và bộ điều khiển lab dùng .NET, JavaScript và Python. `cargo fmt`, Clippy và 110 test Rust đạt. Ba test máy chủ cần fixture riêng do D chạy qua G4 và G7.

```bash
cargo fmt --all --check
cargo clippy --locked -p posql-server -p posql-tds --all-targets --all-features -- -D warnings
cargo test --locked -p posql-server -p posql-tds --all-features
out=$(mktemp -d)
client=tests/clients/orm
cargo build --locked -p posql-server
cp "${CARGO_TARGET_DIR:-target}/debug/posql-server" "$out/gateway"
cargo build --locked -p posql-server --features catalog-lab
python3 -B "$client/observe95.py" --binary "${CARGO_TARGET_DIR:-target}/debug/posql-server" --out "$out/meta.json"
python3 -B "$client/extend95.py" --binary "$out/gateway" --out "$out/ext.json"
python3 -B "$client/reload.py" --format5 --binary "$out/gateway" --out "$out/live.json"
python3 -B "$client/overlap92.py" --format5 --binary "$out/gateway" --out "$out/overlap.json"
python3 -B "$client/stream95.py" --binary "$out/gateway" --out "$out/stream.json"
python3 -B "$client/back95.py" --binary "$out/gateway" --old "$G94_GATEWAY" --out "$out/back.json"
```

## Bàn giao G9.4

**Bản ghép `4183949`.** [Chức năng đạt trong lab, BENCH-94 còn mở](../g9.4/results.md). Giữ kiểm thử hủy và biên ROW khi thêm dạng truy vấn. Đối chiếu thời gian đọc hàng đầu và ghi TLS nếu R17 chậm lại.

**Đã triển khai trên `g94/a-tds` từ [kế hoạch](../g9.4.md#giới-hạn-kế-hoạch-và-review) `d29c78c`.** Phụ thuộc core `5c8283f`, catalog `79aa685`, compiler `67324f2` và adapter `5c45992`. Các số dưới đây là kiểm tra của A trong lab. D chốt riêng [nghiệm thu ứng viên](../status.md#bàn-giao-g94) và [BENCH-94](../g9.4/performance.md). Giữ hoãn 207 đường PERF-08 và để mở staging 0/11.

| Việc | Kết quả và bàn giao |
|---|---|
| A94.1 · META-94 | [Máy chủ Rust](../../crates/posql-server/src/main.rs) nhận format 4, dùng bộ giải mã vô hướng của format 3. B nhận đúng một bind `@n int` cho R15–R26. [Đầu quan sát riêng](../../tests/clients/orm/observe94.py) tại `96bd15a` xác nhận 48 RPC mỗi client, tổng 144, mỗi RPC có một đối số ordinal 1, INTN `0x26`, bề rộng 4 byte. API client kiểm tên, giá trị và kết quả theo fixture. Log Rust chỉ ghi thông tin kiểu. Không lộ giá trị hay SQL. |
| A94.2 · JOIN và LIMIT | [Vector máy chủ](../../crates/posql-server/src/typed_rpc/relational.rs) ghép bộ đọc TDS, compiler, bộ thực thi giả và bộ ghi. RIGHT bù NULL bên trái, FULL bù cả hai. So từng byte COLMETADATA, ROW, DONE. Tách RPC thành gói 4.096 byte, thử 6 và 7 nguồn, T-SQL 8.192 và 8.193 byte. Thân 128 KiB có dữ liệu thừa trả 50001, thêm một byte làm mất đồng bộ và đóng phiên. A kiểm riêng R15.SKU trên gateway tắt chẩn đoán, ba client đều đọc đúng hai đầu miền bigint. Ba lượt này nằm ngoài 144 RPC và ma trận chức năng. |
| A94.3 · Nhóm và tập hợp | [Vector DECIMALN](../../crates/posql-tds/src/response.rs) cho precision 38 và scale 2 hoặc 6 gồm hệ số có dấu, NULL, số lớn nhất và tập rỗng. C giữ hệ số chính xác, A mã hóa độ dài 17 byte gồm dấu. Hai nhánh UNION ALL dùng chung một slot PG, phát một bộ kết quả. Bind thiếu, trùng, sai kiểu hoặc hai nơi dùng không đồng nhất trả 50001 trước PG. Cùng phiên vẫn nhận NULL có kiểu và bind mới. Kiểm NOCOUNT ở cả hai trạng thái cùng DONEINPROC và DONEPROC. |
| A94.4 · STREAM-94 | [Tedious qua TLS](../../tests/clients/orm/stream94.py) ở `0524c70`, gateway S4 `5f7dacf` và PG 17.12 ghi 16 lượt thành công với 4.664 hàng. C kiểm trần ở kết quả cuối. JOIN 1.000 hàng tốn 13.000 byte ROW, UNION ALL 5.996 byte kể cả NULL đầu tiên. Hàng 1.001 của hai dạng, vượt 1 MiB đúng một byte và lỗi trước hàng đầu đều trả 50002, đóng phiên lỗi. Không cộng hàng dở vào số liệu thành công. Phiên khác vẫn đọc được. |
| A94.4 · LIVE-94 | [Nạp lại](../../tests/clients/orm/reload.py) từ chối 15 trường hợp, gồm đổi format, đảo PK và xóa cạnh FK. [Reader đang chạy](../../tests/clients/orm/overlap92.py) nhận đủ 1.000 hàng với schema cũ khi thêm và đổi tên cột. Kiểm ATTENTION và mất kết nối khi đợi khóa, đang truyền dưới SIGHUP hoặc SIGTERM. STREAM-94 còn quan sát PG thực thi GROUP BY trên 500.000 bản ghi bổ sung trước khi gửi ATTENTION. Đã thấy yêu cầu hủy tới PG, không còn phiên sau dọn. |
| A94.5 · BENCH-94 | [Ứng dụng thử .NET](../../tests/clients/orm/efcore/Bench94.cs) giữ riêng một kết nối cho từng worker. Tách `cold_us` khỏi lượt đo. Dapper báo `first_us` khi ReadAsync trả hàng đầu, bỏ trường đó khi rỗng và với LINQ ToListAsync. A đã kiểm tín hiệu thời gian với R06, R12, R17 và R24 rỗng ở một phiên. Không tính sáu lượt thử này vào lịch BENCH-94. D chỉ ghép thời gian máy chủ khi chạy chẩn đoán riêng. `setup_us` bao gồm `tds_tls_us`, tách khỏi thời gian lệnh. Ghép `decode_us`, `compile_us`, `first_us`, `encode_us`, `write_us`, `row_wait_us` bằng cặp phiên và yêu cầu. STREAM-94 đã đối chiếu 7 lần mở phiên và 16 lần hoàn thành. Không dùng thứ tự log để đoán sự kiện PG. |

**Kiểm lại.** A chạy `cargo fmt --check`, Clippy với `-D warnings` và test hai crate Rust tại `e3bc703`. Đạt 52 test TDS và 53 test máy chủ. Ba test máy chủ cần fixture được giao D chạy qua `tests/g4.py` và `tests/g7_stall.py`. [CHG-011](../coordination.md#chg-011) và [ADR 0010](../decisions/0010-g94.md) giữ giới hạn đọc. Chỉ client lab dùng C#, Node.js và Python. Dùng checkout sạch với bộ phụ thuộc client đã cài, bản Release của gateway và bản lab riêng.

```bash
cargo test --locked -p posql-tds -p posql-server
out=$(mktemp -d)
cargo build --locked --release -p posql-server
CARGO_TARGET_DIR="$out/lab" cargo build --locked -p posql-server --features catalog-lab
client=tests/clients/orm
gateway="${CARGO_TARGET_DIR:-target}/release/posql-server"
python3 "$client/observe94.py" --binary "$out/lab/debug/posql-server" --out "$out/types94.json"
python3 "$client/stream94.py" --binary "$gateway" --out "$out/stream94.json"
for version in 3 4; do
  for check in reload overlap92; do
    python3 "$client/$check.py" --binary "$gateway" "--format$version" --out "$out/$check-v$version.json"
  done
done
```

## Bàn giao G9.3

**[Bản ghép `b439cd3`](../g9.3/results.md).** D xác minh [192 tham số RPC](../evidence/g9/b439cd3/g9.3/types.json) cùng xử lý hàng trên binary lab. [Kiểm luồng TLS](../evidence/g9/b439cd3/g9.3/stream93.json) dùng binary Release. Tiếp tục giữ kiểm lỗi sau khi đã trả một phần kết quả.

**Đã triển khai bằng Rust trên `g93/a-tds`.** Nền [kế hoạch](../g9.3.md#giới-hạn-kế-hoạch-và-review) `ef93624`, giao diện `2d7ba6d`, catalog `99e98eb`, fixture `3d98282`, compiler và nhận dạng NOCOUNT `0f41b35`. Mã và test A tại `7d200ba`, `8b696b2`, `c124994`, `6752f59` và `4d09496`. Xem [ADR 0009](../decisions/0009-g93.md), [tiêu chí](../g9.3/acceptance.md) và [sổ ghép của D](../status.md#bàn-giao-g93).

| Việc | Giao diện đã bàn giao | Kiểm chứng riêng của A |
|---|---|---|
| A93.1 · RPC-93, LIMIT-93 | [Khai báo](../../crates/posql-tds/src/rpc/declaration.rs) giới hạn 32 tham số và 8.192 byte khai báo trên format 3. Phân biệt dấu phẩy của precision và scale. B nhận bind có tên và kiểu kể cả NULL | Thử qua TLS với đầu nhận lab `7d200ba`, 32 RPC mỗi client, tổng 192 tham số qua EF Core LINQ, Dapper và Tedious. Đầu nhận chủ động trả 50001 sau giải mã để tách bước kiểm này khỏi chạy PG |
| A93.2 · NUM-93 | [Giải mã](../../crates/posql-tds/src/rpc/scalar.rs) kiểm độ dài, dấu và hệ số. SqlClient 6.1.8 gửi NUMERICN 0x6C dài 17 byte cho decimal(12,2). Tedious 18.6.1 gửi DECIMALN 0x6A dài 9 byte. Cả hai phải khớp precision và scale, kể cả NULL | [Test byte](../../crates/posql-tds/src/rpc/tests/v3.rs) kiểm mốc 1, 9, 10, 19, 20, 28, 29, 38 chữ số, biên có dấu, giá trị tràn và scale bằng precision. Đầu ra decimal(12,2) dài 9 byte gồm dấu |
| A93.3 · TIME-93, BYTES-93 | [Mã hóa ROW và metadata](../../crates/posql-tds/src/scalar.rs) giữ bề rộng, số ngày, tick, thứ tự GUID và đơn vị UTF-16. C dùng cùng chi phí token khi tính trần phản hồi | Kiểm sáu vector của Tedious, datetime2 scale 0–6 ở tick cuối ngày, biên số gần đúng, NULL, dữ liệu rỗng, 8.000 byte nhị phân và 4.000 đơn vị UTF-16. [Schema không hợp lệ](../../crates/posql-tds/src/response.rs) bị từ chối trước metadata kể cả tập rỗng |
| A93.4 · LIVE-93, STREAM-93 | Trên format 3, chỉ nhận `SET NOCOUNT ON` hoặc `OFF` ở SQLBatch riêng. Trạng thái thuộc từng kết nối. SIGHUP vẫn cần bật trên Unix, giữ cùng format và chưa công bố khi PG chưa COMMIT | [Test máy chủ](../../crates/posql-server/src/typed_rpc.rs) kiểm sai scale trả 50001 trước PG và lệnh sau vẫn đọc được. [Test thời hạn](../../crates/posql-server/src/reload.rs) kiểm ưu tiên rút phiên khi phản hồi đã sẵn sàng đúng hạn. D kiểm nạp lại thật trên bản ghép |

### Kiểm lại A

`cargo test --locked -p posql-tds -p posql-server --all-targets --features catalog-lab` trên mã đã chốt đạt 51 test TDS, 50 test server. Ba test server cần fixture riêng. Clippy cùng tham số với `-- -D warnings` đạt. Chỉ khi build với feature `posql-server/catalog-lab` và đặt `POSQL_PROFILE=1`, sự kiện `profile=rpc_type` mới ghi thứ tự truyền, kiểu đã kiểm, token và cỡ tối đa. Không ghi tên tham số, giá trị, SQL hoặc chiều dài thực.

Trên bản ghép có executor của C, dùng [runner STREAM-93](../../tests/clients/orm/stream93.py) cùng [client Tedious](../../tests/clients/orm/tedious/stream93.mjs) sau khi cài dependency theo lockfile.

```sh
python3 tests/clients/orm/stream93.py --binary target/release/posql-server \
  --catalog crates/posql-catalog/src/lab-v3.toml --out /tmp/stream93.json
```

Lần kiểm phát triển trên PG 17.12 tạm qua TLS xác nhận 32 cột, 214 ROW đầu mỗi ROW 4.883 byte. ROW cuối 3.613 hoặc 3.614 byte đạt tổng 1.048.575 hoặc 1.048.576 byte. Với 3.615 byte, không gửi ROW cuối. Đã thử dừng đọc 120 ms ở hàng đầu, cả hai trạng thái NOCOUNT, đúng 1.000 hàng, lỗi khi gặp hàng 1.001 và lỗi CAST trước hàng đầu. Cả ba ca lỗi trả 50002, token kết thúc thất bại rồi đóng. Tedious có thể báo thêm `ESOCKET` sau ERROR. Client kiểm riêng thứ tự sự kiện và không xem ngắt kết nối đơn thuần là đạt. Phiên khác đọc JOIN đúng năm lần. Sau dọn còn 0 kết nối tới PG. D lưu kết quả chạy lại trên SHA ứng viên riêng.

Đã đọc review `8394ead` của `g92/a-tds@7e3a882`. Hai lưu ý về ưu tiên thời hạn và nạp lại tự chọn đã có kiểm tra cho format 3. Không ghi lên nhánh review. Hoãn PERF-08 và 207 đường, giữ staging mở 0/11.

## Bàn giao G9.2

**[D xác nhận bản ghép `addb279`](../g9.2/results.md).** D đã kiểm cả lỗi kết thúc của SqlClient sau khi sửa BIT và [sáu ca đang truyền](../evidence/g9/addb279/g9.2/overlap.json) bằng Tedious. Khi thay loại cột, kiểm cả metadata tập rỗng và cột nullable phía phải LEFT JOIN.

**26-12-2026 · Luồng A · [G9.2](../g9.2.md) · [ADR 0008](../decisions/0008-g92.md) · [Điều kiện nghiệm thu](../g9.2/acceptance.md).** Đã ghép Rust trong lab. Chỉ bật RPC chuỗi và nạp lại cho `catalog-v1` format 2. PERF-08 tiếp tục hoãn, staging mở 0/11.

- **A92.1–2 · [RPC](../../crates/posql-tds/src/rpc.rs) → B/C.** SqlClient gửi lệnh và khai báo theo vị trí. Tedious gửi `@statement`, có `@params` khi truyền giá trị. Ghép từng đối số dữ liệu theo tên kể cả khi đảo thứ tự. B nhận `BindValue::Int` và `NVarChar { units, value }`. C nhận cỡ khai báo, phân biệt NULL (`0xffff`) và rỗng (0). Cho phép 1–4.000 đơn vị UTF-16, TYPE_INFO từ 2 đến 8.000 byte chẵn. Dữ liệu phải nằm trong cả hai giới hạn, không cắt theo cột đầu ra. Giữ PLP cho hai chuỗi điều khiển, trần thân RPC 128 KiB, tối đa 32 bind. [Ca 50001](../../crates/posql-server/src/typed_rpc.rs) dùng bộ thực thi giả để kiểm lỗi trước PG và hai lệnh hợp lệ tiếp theo trên cùng phiên.
- **A92.3 · [Kết quả](../../crates/posql-tds/src/response.rs) → D.** R05 thiếu bí danh trả nhãn rỗng, INTN nullable nhưng có đúng một hàng khác NULL. [Ca tràn 50002](../../crates/posql-server/src/stream/count_overflow.rs) mô phỏng lỗi PG trên cả SQLBatch và RPC. R06.01 từng làm SqlClient mất đồng bộ khi đọc token tiếp theo. Cột bit bắt buộc nay dùng BIT `0x32` với một byte giá trị, kể cả Regions trong R03. Cột có thể NULL vẫn dùng BITN `0x68` với tiền tố độ dài. LEFT JOIN dùng INTN, NVARCHAR và BITN nullable ở phía phải ngay cả khi thiếu hàng. SQLBatch kết thúc bằng DONE. RPC thành công trả DONEINPROC, RETURNSTATUS và DONEPROC.
- **A92.4 · [Nạp lại](../../crates/posql-server/src/reload.rs) → D.** Trên Unix bật `POSQL_CATALOG_RELOAD=1`, thay tệp thường `POSQL_CATALOG_FILE` nguyên tử rồi gửi SIGHUP. Mặc định tiến trình bỏ qua SIGHUP. Kiểm tuần tự và gộp tín hiệu chờ. Kể cả khi digest không đổi, vẫn kiểm toàn bộ PG trong hạn 5 giây gồm thời gian chờ suất kiểm dùng chung. Trong lúc suất bận, `/ready` có thể báo 503. Khi PG xác nhận COMMIT, một lần công bố đổi cùng lúc catalog và backend, tăng `posql_catalog_epoch` từ giá trị đầu 1. Theo dõi `posql_catalog_reload_published_total`, `posql_catalog_reload_rejected_total`, `posql_catalog_reload_unchanged_total`. Hai trường hợp sau giữ phiên và epoch.
- **A92.4 · [Phiên](../../crates/posql-server/src/main.rs) → C/D.** Ghim trước mở PG, [kiểm lại LOGINACK](../../crates/posql-server/src/login.rs) và từng yêu cầu. Đóng phiên cũ nhàn rỗi, kể cả khi đã nhận một phần khung. Lệnh được nhận trước công bố có thể hoàn tất trong `POSQL_DRAIN_SECONDS` (mặc định 10 giây) và hạn trả kết quả. Nếu quá hạn, [hủy PG](../../crates/posql-server/src/stream.rs), loại phiên và không nối ACK vào gói dở. SIGTERM ưu tiên hơn công bố. Với format 2, dừng nhận thêm lệnh và rút cả phiên hiện hành.

**Kiểm lại.** `cargo test --locked -p posql-tds -p posql-server` đạt 42 test TDS và 48 test server. Ba ca PG/TLS cần fixture riêng từ `tests/g4.py` và `tests/g7_stall.py`. Clippy `--all-targets -- -D warnings` đạt. D đã thử 84/84 biến thể qua EF Core LINQ, Dapper và Tedious sau khi sửa BIT. Xem [bảng chung](../status.md) để xác nhận SHA nghiệm thu, lần chạy PG thật, dọn khóa, nạp lại và hai image.

## Bàn giao G9

**[D xác nhận G9.1](../g9/results.md) · `4271fb7`.** Tedious khởi tạo sạch, 10 truy vấn RPC và SQLBatch Regions đúng token, kết quả và metadata. Dùng `catalog-v1` để nhận `@statement`. Hai image đã kiểm bind int NULL và hai biên, lặp SET bị từ chối rồi tiếp tục đọc được, lỗi muộn 50002 đóng kết nối. [Phần bàn giao G9.2](../status.md#bàn-giao-g9). Hoãn PERF-08 và giữ staging mở 0/11.

**G9.1 · Kiểm riêng `posql-tds`.** Đã đối chiếu [lỗi khởi tạo và lỗi RPC ở G9.0](../g9/baseline.md) với Tedious 18.6.1. Đạt 38/38 test Rust của crate, fmt và Clippy với `-D warnings`. [Bảng chung](../status.md#bàn-giao-g9) ghi riêng kết quả chạy thực từ client qua PostgreSQL. Giữ PERF-08 hoãn và staging mở 0/11.

### Hợp đồng phiên catalog

Chỉ nhận [mẫu khởi tạo](../../crates/posql-tds/src/lib.rs) ở yêu cầu đầu tiên sau đăng nhập, dưới dạng SQLBatch trên hồ sơ `catalog-v1`. So đủ 15 dòng SET mặc định theo thứ tự. Trả DONE không có số hàng, không thay NOCOUNT và không chuyển batch này xuống PG. Thêm câu lệnh, đổi giá trị, bỏ dòng hoặc lặp lại batch ở yêu cầu sau đều nằm ngoài hợp đồng. Hai hồ sơ G8.1 vẫn dùng đường cũ.

| Thiết lập của Tedious | Hiệu lực trong G9.1 |
|---|---|
| ANSI_NULLS ON, QUOTED_IDENTIFIER ON | Phép so sánh với NULL theo logic ba trị. Chỉ nhận định danh và phép so sánh do compiler cho phép |
| IMPLICIT_TRANSACTIONS OFF, TRANSACTION ISOLATION LEVEL READ COMMITTED, XACT_ABORT OFF | C dùng một giao dịch PG chỉ đọc, READ COMMITTED, cho từng câu. Chưa có giao dịch kéo dài giữa hai yêu cầu |
| LANGUAGE us_english, DATEFIRST 7, DATEFORMAT mdy | Ngôn ngữ đã trả lúc đăng nhập. Không có phép tính hay giải mã ngày tháng trong R01–R03 |
| TEXTSIZE 2147483647 | Không cắt chuỗi. Kiểu chữ duy nhất trong phạm vi trả về là nvarchar(50) |
| ANSI_NULL_DFLT_ON ON, ANSI_PADDING ON, ANSI_WARNINGS ON, ARITHABORT ON, CONCAT_NULL_YIELDS_NULL ON, NUMERIC_ROUNDABORT OFF | Tập đọc hiện tại không có DDL, ghi, phép toán thập phân hoặc nối chuỗi chịu ảnh hưởng. Phải kiểm lại ngữ nghĩa khi mở các phép toán đó |

### Đầu ra cho B, C và D

- **A → B.** [RPC](../../crates/posql-tds/src/rpc.rs) giữ đối số vị trí hoặc tên `stmt` và `params` như cũ. Riêng catalog nhận thêm cặp `@statement`, `@params` đúng thứ tự của Tedious. Khi không bind, Tedious chỉ gửi `@statement`. Kiểm tên, cờ input, khai báo int, giá trị INT4 hoặc INTN kể cả NULL và phần dư. B vẫn kiểm biến chưa khai báo hoặc chưa dùng, số bind và miền giá trị TOP, OFFSET, FETCH.
- **B/C → A.** [COLMETADATA](../../crates/posql-tds/src/response.rs) theo thứ tự cột, đúng bí danh và cờ cho phép NULL ngay cả khi trang rỗng. Int không NULL dùng INT4, int nullable dùng INTN dài 4, bit dùng BITN dài 1. NVARCHAR có độ dài tối đa 100 byte. Đã kiểm theo byte cả hai biên int, NULL và giá trị bit.
- **A → D.** [Client Tedious độc lập](../../tests/clients/orm/tedious/g91.mjs) dùng một phiên cho [10 biến thể](../../tests/clients/orm/cases.json) R01–R03 qua RPC và một SQLBatch đọc Regions. Kiểm sự kiện lỗi trước khi callback kết nối thành công, kiểu, độ dài, cờ NULL, tên cột và thứ tự qua `columnMetadata`. Đối chiếu từng hàng, tổng số hàng và các sự kiện kết thúc DONE với RETURNSTATUS khi có RPC. D kiểm [cả ba client](../g9.md) riêng biệt. Toàn bộ logic giao thức của gateway vẫn nằm trong Rust.

## Bàn giao G8.1

**[Kết quả bản ghép `44854f0`](../g8.1/results.md).** Đã kiểm hai hạn mức phiên, chỗ dự trữ, cửa sổ lỗi IP, log hữu hạn và TLS. `8efdb31` tách từ chối do IP khỏi `login_failures`. `31ded9d` và `b0cd036` phân biệt từ chối đã gửi xong với lỗi I/O kết thúc phiên. Kiểm lại cả EOF sạch, timeout đọc và hủy. Hoãn 207 đường. Giữ G7 và staging mở 0/11. Các mốc dưới đây ghi quá trình thực hiện.

**[Kế hoạch](../g8.1.md) · CHG-007 · v0.7.1.** Luồng A dùng giao diện `posql-core` tại `c5bc82a` sau kế hoạch `d601ffd`. Đối chiếu với G8 `b5d0933` và hồ sơ `eaa4db2`. Giữ G7 `f31d5a7` làm mốc và đích quay lui. [Staging](../g4/acceptance.md) mở 0/11.

| Việc | Thay đổi | Bằng chứng cần ghép |
|---|---|---|
| A81.1 · V3 · LOG-81 | `a4e5753` · [Bộ ghi](../../crates/posql-server/src/logging.rs) nhận tối đa 1.024 sự kiện 512 byte, một luồng ghi riêng, thử gửi đúng một lần. Truy vấn thành công dùng bộ đếm. Giữ sự kiện hủy và mẫu chẩn đoán | C chuyển `profile=pg` qua cùng giao diện. D xác nhận đủ ba loại mẫu và các mốc hủy, đo lúc nơi nhận chậm và dừng |
| A81.2 · V1 · FAIR-81 | `29d22f9` · [Admission](../../crates/posql-server/src/admission.rs) dành chỗ P cuối cho IP chưa giữ P khi P ≥ 3 và I < P. Giữ P32, I16, S16. Không thêm biến cấu hình | D đối chiếu `posql_preauth_reserved_rejected_total` riêng với lý do đầy P hoặc I. Khi còn chỗ dự trữ và S, readiness vẫn kiểm PG |
| A81.3 · V4 · AUTH-81 | `1c5df4e` · [LOGIN7](../../crates/posql-server/src/login.rs) kiểm lại trước xác thực và khi đổi P sang S. Giữ cửa sổ lỗi 60 giây qua đăng nhập hợp lệ, giữ phiên S hiện hữu | Từ `8efdb31`, D chỉ cộng `posql_login_cooldown_rejected_total` khi tạm dừng sau LOGIN7. Bản review `6655f71` còn gộp phản hồi 18456 này vào tổng lỗi đăng nhập. C kiểm chưa mở PG. B/D kiểm NOCOUNT của phiên cũ |
| A81.4 · V5 · TLS-81 | `401cb33` · [Chính sách TDS](../../crates/posql-tds/src/tls.rs) dùng OpenSSL qua `tokio-openssl` 0.6.5. Chỉ TLS 1.2 với ECDHE, chứng chỉ RSA hoặc ECDSA, AES-GCM 128 hoặc 256. Tắt nối lại phiên TLS và thương lượng lại | D đối chiếu bốn bộ đếm `posql_tls_ecdhe_{rsa,ecdsa}_aes{128,256}_gcm_total` sau bắt tay trên binary và hai image. C giữ xác minh PG khi đọc và hủy |

**Cách đọc log.** Ngoài cửa sổ đo, D chờ `posql_log_queue_depth` về 0 và kiểm `posql_log_attempted_total` bằng tổng ba bộ đếm `posql_log_{written,dropped,errors}_total`. Độ sâu gồm chỗ vừa giữ, loại trừ sự kiện đang ghi. `written` chỉ tăng sau khi ghi và flush thành công. `posql_log_queue_peak` ghi mức cao nhất quan sát khi giữ chỗ. Khi rút phiên, chờ luồng ghi tối đa 200 ms trong hạn còn lại. Nếu nơi nhận vẫn dừng, có thể mất log cuối. Chẩn đoán thiếu mẫu cần chạy lại và giữ minh chứng lượt thiếu.

**Kết quả riêng của A ở `7017dce`.** Đạt fmt, Clippy `--all-targets -- -D warnings` và 69 ca mặc định gồm 35 ca server, 34 ca TDS. Đã dùng bộ tiếp nhận TLS của dịch vụ trong [ví dụ đo phản hồi](../../crates/posql-tds/examples/response_bench.rs) và ca ghi TLS bị chặn. Mô phỏng chỗ cuối cho kết quả 10/10 lượt nguồn thứ ba thành công, đúng một trong hai lượt đồng thời nhận được chỗ. Thử đồng hồ tại hai biên 60 và 30 giây cùng các điểm cách biên 1 ms. Trong ca log có 6 sự kiện, 2 ghi thành công, 3 bị bỏ và 1 ghi lỗi. Ba ca `postgres_stalled_*` dùng PG tạm để D chạy riêng.

**Xét bản ghép.** Giữ mô phỏng tách khỏi thử nghiệm với SqlClient và PG. Đối chiếu `profile=tds` với hàng đầu, thời gian mã hóa, ghi TLS và thời gian chờ hàng. Tắt chẩn đoán khi [chấm PERF-08](../g8.1/performance.md). Chỉ xác nhận theo [ma trận](../g8.1/acceptance.md) trên cùng một SHA đủ bằng chứng.

## Bàn giao G8

**25-12-2026 · [Kết quả bản ghép b5d0933](../g8/results.md).** D đã kiểm cả hai hồ sơ. Hạn PRELOGIN đo được 3.004 và 3.001 ms sau làm tròn. Khi giữ một lượt P, client cùng IP vẫn đăng nhập được nếu còn chỗ. Hết chỗ S trả 50002. Kiểm IP, cooldown, 18456 và phục hồi bằng cấu hình nhỏ. [SIGTERM và quay lui](../evidence/g8/b5d0933/lab-20261224/functional/lab.json) đọc lại trên G7 sau khoảng 410 ms. [Kiểm riêng tài nguyên](../evidence/g8/b5d0933/lab-20261224/functional/lifecycle.json) tách probe PG và phiên xử lý dữ liệu. Hạn tổng ở từng pha và bảng 1.024 IP dùng bộ thử Rust.

**A → D.** Giữ đường hủy, hạn mức, trạng thái và bộ đếm theo [v0.7](../contracts.md). Khi chẩn đoán PERF-08, ghi thời gian đến hàng đầu và hoàn tất ghi TLS ở các lượt chậm. Chưa có chứng cứ quy nguyên nhân cho tầng tiếp nhận.

### Phạm vi và các bước kiểm thử

**24-12-2026 · [CHG-006](../coordination.md) · [v0.7 của ứng viên](../contracts.md).** G7 đã ghép tại `11a4113`. Mốc đối chứng và quay lui là [bản đã đo `f31d5a7`](../g7/results.md). [Rà soát G7](../g7/review.md) cho thấy thời gian bắt tay chiếm chỗ của phiên ngay từ lúc nhận TCP. A đã triển khai [hai giới hạn độc lập](../g8/admission.md) cho cả hai hồ sơ SQL theo kế hoạch `f8a4a66`. [Staging](../g4/acceptance.md) vẫn mở 0/11.

### Kết quả kiểm tra riêng của A

- **ADM-08.** [Bộ điều khiển](../../crates/posql-server/src/admission.rs) giữ chỗ ngay trong vòng nhận TCP. [Đăng nhập](../../crates/posql-server/src/login.rs) tính cả hai hạn từ lần nhận đó. Hai LOGIN7 hợp lệ cùng xin chỗ cuối trong bộ thử, chỉ một lần gọi bộ mở PG giả. Lượt còn lại nhận đúng 50002. Yêu cầu đăng nhập bị từ chối và sai cấu trúc cùng nhận 18456.
- **PEER-08.** Kiểm tra IP ánh xạ, hai IP độc lập, 16 lượt chờ và một lượt hợp lệ khi cho phép 17 lượt cùng IP. Với đủ 1.024 IP giả lập, giữ được bản ghi đang dùng, thu hồi bản ghi rảnh theo thứ tự đã chốt và dọn hết sau khi hết hạn. Đăng nhập sai cấu trúc và lỗi PG không kích hoạt thời gian tạm ngừng.
- **LIFE-08.** Dùng đồng hồ Tokio điều khiển được trong các ca kiểm thử. Đã thử hết hạn và tín hiệu dừng riêng ở năm điểm chờ gồm PRELOGIN, TLS, LOGIN7, mở PG và ghi LOGINACK. Chỗ được trả sau khi tác vụ kết thúc hoặc bị hủy. Kiểm thêm probe quá 3 giây, lỗi, bận và thay đổi trạng thái trong lúc probe chạy.

Kiểm tra cục bộ đạt 32 ca TDS và 27 ca server. Đã đạt fmt và Clippy với `-D warnings`. Ba ca server cần PostgreSQL tạm chạy riêng qua D. D xác nhận lại [trên bản ghép](../g8/acceptance.md) bằng SqlClient và PG thực. C kiểm độc lập số phiên, khóa và đường hủy. Các ca dùng đồng hồ giả không đo thời gian qua mạng.

### Kế hoạch và điều kiện bàn giao

| Việc | Đầu vào và tệp do A giữ | Điều kiện bàn giao |
|---|---|---|
| A8.1 · Tuần 1 · ADM-08 | Cùng D chốt tên biến, miền, nghĩa từng bộ đếm và lỗi. Bắt đầu ở [config.rs](../../crates/posql-server/src/config.rs), thêm mô hình trạng thái và đồng hồ điều khiển được trong `posql-server/src/admission.rs` | Kiểm mặc định, giá trị biên và cấu hình sai trước khi mở cổng. Giao D bảng chuyển trạng thái, C nhận điểm được phép mở PG và điều kiện thu hồi |
| A8.2 · Tuần 2 · ADM-08 | Sau A8.1, tách bước nhận đủ PRELOGIN ở [transport.rs](../../crates/posql-tds/src/transport.rs). Sửa vòng nhận TCP và `Gateway::serve` trong [main.rs](../../crates/posql-server/src/main.rs) | Mặc định 32 lượt trước xác thực, 3 giây cho PRELOGIN trong tổng 10 giây đến hết LOGINACK. Chỉ LOGIN7 hợp lệ mới xin một trong 16 chỗ phiên trước khi mở PG. Kiểm byte 18456, 50002, hai lượt cùng xin chỗ cuối và giải phóng chỗ trên mọi nhánh lỗi |
| A8.3 · Tuần 3 · PEER-08 | Sau A8.2, phân loại nội bộ từ chối LOGIN7 trong [lib.rs](../../crates/posql-tds/src/lib.rs). Giữ giới hạn theo IP, lịch sử lỗi có thời hạn và dọn bảng ở `admission.rs` | Kiểm NAT, IP độc lập, hạn tạm ngừng, hết hạn và thu hồi khi đủ 1.024 IP bằng dữ liệu giả lập. D nhận cấu hình nhỏ để thử client đúng trên cùng IP với một lượt đang bắt tay |
| A8.4 · Tuần 3–4 · LIFE-08 | Ghép [health.rs](../../crates/posql-server/src/health.rs), [metrics.rs](../../crates/posql-server/src/metrics.rs) và đường dừng trong `main.rs`. Đối chiếu đường hủy của [stream.rs](../../crates/posql-server/src/stream.rs) với C và D | Xác minh readiness trước và sau probe, bộ đếm theo lý do, SIGTERM khi có cả hai loại kết nối, hết hạn dừng và phiên cũ tiếp tục đọc. C xác nhận phiên và khóa PG. D lưu kết quả hai hồ sơ, số liệu đã lọc và SHA theo [ma trận](../g8/acceptance.md) |

A giữ kiểm thử Rust. Chạy từ gốc repo, đối chiếu từng ca theo bảng [bàn giao kiểm thử](../g8/admission.md#bàn-giao-cho-d-và-c).

```sh
cargo fmt -p posql-tds -p posql-server --check
cargo test --locked -p posql-tds -p posql-server --all-targets
cargo clippy --locked -p posql-tds -p posql-server --all-targets -- -D warnings
```

D giữ `tests/g8_lab.py`, client .NET, image và CI. Kiểm riêng lỗi 50002 khi hết chỗ phiên vì [phép thử cũ](../../tests/clients/dotnet/Program.cs) chấp nhận cả lỗi vận chuyển. Với CAN-08, A và C xác nhận lại hủy lúc chờ khóa và ghi TLS dở khi [bộ thử bỏ chỉ mục phụ](../g8/plans.md). Nếu sai hạn, vượt trần, còn khóa hoặc lộ dữ liệu, dừng ứng viên, lưu ca hồi quy và thực hiện [BACK-08](../g8/acceptance.md).

## Bàn giao G7

**24-12-2026 · Ứng viên `f31d5a7`.** A đã ghép [CHG-005](../coordination.md) theo [hợp đồng v0.6](../contracts.md) và [mẫu S/J/K](../g7/workload.md). Trên SHA này, 31 test thường của `posql-tds` và 15 test thường của `posql-server` đều đạt. Ba ca hủy cần PostgreSQL tạm và chạy riêng. D tổng hợp thời gian dọn phiên, kết quả SqlClient, tải và quyết định giữ hay loại trong [báo cáo G7](../g7/results.md). Staging vẫn mở.

### A7.1 · Giữ tương thích với G6

[Transport](../../crates/posql-tds/src/transport.rs) giữ gói PRELOGIN `0x12` khi bắt tay TLS. [RPC](../../crates/posql-tds/src/rpc.rs) vẫn nhận các tên điều khiển của `sp_executesql` theo `595b5f3`. Tham số dữ liệu giữ dấu `@` và phải khớp khai báo int. Hai test `fixture_bytes_and_packet_boundaries` giữ byte chuẩn của Customers khi NOCOUNT tắt, kể cả trang rỗng. Mọi gói tối đa 4.096 byte, chỉ gói cuối có EOM.

### A7.2 · Tách trạng thái phiên khỏi executor

[Gateway](../../crates/posql-server/src/main.rs) chỉ mở vòng xử lý sau LOGIN7 và kết nối PG thành công. Mỗi kết nối bắt đầu với NOCOUNT tắt. B phân loại toàn bộ lệnh theo hồ sơ. Chỉ `sales-v2` nhận bốn mẫu S qua SQLBatch. S1 và S2 trả một giá trị `nvarchar(50) NOT NULL`, tên cột rỗng nếu bỏ bí danh. S3 và S4 trả một DONE, không có cột hay hàng. Gateway chỉ đổi cờ sau khi ghi thành công, với hạn ghi 10 giây.

Test trên luồng TDS trong bộ nhớ dùng executor giả để đếm chính xác lượt gọi. Hai phiên X và Y tách biệt. SET lặp không đảo cờ, lỗi 50001 giữ nguyên trạng thái, kết nối mới Z trở về OFF. Cả kịch bản có 8 lệnh phiên thành công, 1 yêu cầu bị từ chối, 5 lần gọi executor và 9 hàng dữ liệu. Chỉ 5 lần thực thi đi vào biểu đồ thời gian truy vấn. [Client SqlClient](../../tests/clients/dotnet/Sales.cs) kiểm độc lập cùng các bộ đếm trên PG thật.

### A7.3 · Kiểu và token kết thúc

[Bộ ghi](../../crates/posql-tds/src/response.rs) kiểm từng byte của trang J có 0, 3 và 1.000 hàng trên cả SQLBatch và RPC. Cột Paid dùng BITN `68 01`. Trên ROW, `00` là NULL, `01 00` là false và `01 01` là true. K trả một hàng INTN ngay cả khi Total bằng 0. Test mô phỏng lỗi tràn số từ executor xác minh mã 50002 và đóng phiên.

| SELECT | NOCOUNT OFF | NOCOUNT ON |
|---|---|---|
| SQLBatch | DONE với COUNT và số hàng thực | DONE bỏ COUNT, số hàng 0 |
| RPC | DONEINPROC với MORE, COUNT và số hàng thực | DONEINPROC chỉ có MORE, số hàng 0 |

Hai nhánh RPC đều gửi tiếp RETURNSTATUS bằng 0 và DONEPROC khi thành công. Trong cả hai chế độ, số hàng từ executor phải khớp số ROW thực đã mã hóa. Lỗi hoặc hủy không được báo hoàn tất trang.

### A7.4 · Hủy khi chờ khóa và khi ngừng đọc

- [Bộ thử chức năng](../../tests/g7_lab.py) xác nhận phiên đã khóa Customers và đang chờ Orders. Thử ATTENTION và ngắt client ở cả hai trạng thái NOCOUNT. Kiểm riêng CA sai trên kết nối hủy. Hạn dọn dưới 3 giây với TLS hợp lệ, tối đa 7 giây khi xác minh CA thất bại.
- [Bộ thử ghi chậm](../../tests/g7_stall.py) dùng biến thể L có 25.000 đơn, chỉ mục riêng và điểm chờ ở đơn 850. [Test Rust](../../crates/posql-server/src/stream.rs) đọc trọn gói chứa hàng đầu rồi ngừng đọc. [Bộ đồng bộ](../../tests/g4.py) chỉ cho gửi tín hiệu khi TLS thực sự chờ ghi và PG đang chờ khóa trong lúc giữ khóa đọc cả hai bảng. Bốn tình huống kết hợp ATTENTION hoặc ngắt client với NOCOUNT ON hoặc OFF. Phiên khác vẫn đọc được Customers. Kết thúc thử nghiệm, bộ chạy khôi phục L trước khi đo tải.
- A đóng kết nối khi đang ghi dở gói, tránh chèn ACK. C kiểm tra giải phóng khóa và phiên. D chỉ lưu OrderId khi reader đóng thành công, bỏ cả trang nếu có lỗi sau hàng đầu.

### Cách kiểm tra lại

Từ checkout ứng viên, chuẩn bị [môi trường lab](../../README.md), binary Release G7 và client Debug. Đặt `g6` trỏ tới binary Release từ `22b6e86` và `run` tới thư mục kết quả mới. Chạy trước các bài đo tải.

```bash
cargo test --locked -p posql-tds -p posql-server --all-targets
python3 -u tests/g4.py
python3 -u tests/g7_lab.py --g6 "$g6" --out "$run/g7.json"
```

`tests/g4.py` gọi `postgres_stalled_tls` và `postgres_stalled_page`. Bản đầy đủ của `tests/g7_lab.py` gọi `postgres_stalled_join` và ghi thời gian vào `stall_ms`. Chế độ `--quick` bỏ qua phần hủy và quay lui.

### Tối ưu và kiểm tra lại trên `f31d5a7`

- Trong `crates/posql-server/src/stream.rs`, `recv_many` lấy ngay tối đa tám hàng có sẵn và dùng lại vùng chứa cho lần đọc kế tiếp. Không đợi đủ tám hàng. Tác vụ chỉ tiếp tục đọc PostgreSQL khi đã xử lý hết nhóm hiện tại. Hàng đầu được gửi ngay và ghi nhận thời gian riêng. Tín hiệu hoàn tất từ PostgreSQL và số hàng thực vẫn quyết định phản hồi cuối.
- Trong `crates/posql-tds/src/response.rs`, `write_batch` so khớp schema một lần cho nhóm hàng. Các hàng sau chỉ gọi hàm gửi khi đạt kích thước gói. Chuỗi ASCII dài tối đa 50 byte được mở rộng trực tiếp thành UTF-16LE. Các chuỗi khác vẫn kiểm tra giới hạn 50 đơn vị UTF-16. Giữ nguyên gói 4.096 byte, BITN, NOCOUNT và quy tắc hủy khi ghi TLS dở.
- Kiểm thử riêng đạt 31 ca TDS và 15 ca server. Các ca mới xác minh hàng đầu vẫn được gửi ngay, tác vụ dừng đọc ở tám hàng khi gói đầu bị chặn, không gửi token lỗi dở dang, mã hóa đúng chuỗi có ký tự NUL và Unicode, không bỏ hàng khi đóng kênh trước lúc PostgreSQL báo hoàn tất. Kiểm thử với 0, 1, 7, 8, 9, 16, 17, 1.000 và 1.001 hàng. Dùng `cargo test --locked -p posql-tds -p posql-server`. Clippy đạt với `-D warnings`.
- D đã chạy ba ca riêng trên PostgreSQL tạm qua `python3 tests/g4.py` và `python3 tests/g7_lab.py --g6 "$g6" --out "$run/g7.json"`. Đối chiếu CAN-04, CAN-06, CAN-07 và p95/p99 trên bản ghép. Phép đo `response_bench` chỉ thử bộ ghi từng hàng ngoài kênh PostgreSQL. Không dùng nó để suy ra mức thay đổi độ trễ toàn lượt.

D đã kiểm tra cả ATTENTION và ngắt kết nối ở hai trạng thái NOCOUNT. A giữ ca đối chiếu thời điểm hàng đầu của lượt phân trang 256 một phiên.

[Bộ ghi](../../crates/posql-tds/src/response.rs) mượn metadata từ QueryPlan trong suốt phản hồi. Nếu lát cắt cột khác địa chỉ hoặc độ dài, vẫn so sánh đầy đủ trước khi ghi. API nhận bản sao vẫn dùng được. Độ dài tên tính theo đơn vị UTF-16, kiểm biên 128 và 130. Dự phòng 128 byte trong bộ đệm để hàng ngắn đi qua biên gói mà không cần cấp phát lại. Kích thước gói gửi trên mạng vẫn là 4.096 byte. Kiểm hàng đầu, thứ tự, khả năng dừng và dọn kết nối ở cả hai chế độ NOCOUNT.

**[Kết quả trên `f31d5a7`](../g7/results.md).** Đã kiểm 31 ca TDS, 15 ca server và ba ca ghi dở riêng. Tám ca CAN-07 dọn trong 105,203–181,950 ms với CA đúng. Tỷ lệ p95 thời gian đến hàng đầu so với G5 cao nhất là 85,84% trên chín bộ 256 hàng. Bảng ghi thời gian dọn theo ms trong tám ca CAN-07 dùng đúng CA.

| NOCOUNT | Tín hiệu | Chờ khóa Orders | Ghi TLS bị chặn |
|---|---|---:|---:|
| OFF | ATTENTION | 130,575 | 130,548 |
| OFF | Ngắt client | 119,930 | 125,355 |
| ON | ATTENTION | 181,950 | 127,572 |
| ON | Ngắt client | 113,932 | 105,203 |

## Bàn giao G6

**Bản ghép `22b6e86` · hợp đồng v0.5.** Đối chiếu [kết quả từ checkout sạch](../g6/results.md) và [lệnh tái hiện](../g6/benchmark.md). Các số đo riêng dưới đây dùng để kiểm tra từng thành phần.

**23-12-2026 · A6 · Đã ghép trong lab.** A đã kiểm tra riêng giao thức, các ca qua SqlClient và hủy PG theo [kế hoạch G6](../g6.md) tại `14f35f4`. [CHG-004](../coordination.md) mở rộng cách bind TOP ở compiler. Bộ ghi, phần giải mã TDS và vòng đời phiên vẫn dùng mã G5. Staging tiếp tục để mở.

### A6.1 · TDS-06 và PLAN-06

`crates/posql-tds/src/rpc.rs` kiểm tra vị trí và giá trị tham số trên đường truyền với cờ RPC_NOMETADATA, khai báo `@take, @last`, gửi `@last, @TAKE` và hai biên int32. A giao B đúng tên và giá trị, B quyết định thứ tự bind PG. Không lưu mốc ở gateway.

`crates/posql-tds/src/response.rs` đối chiếu từng byte theo [dữ liệu chuẩn](../g6/workload.md), từ header, thứ tự gói, EOM, metadata, từng ROW đến token cuối. SQLBatch kết thúc bằng DONE. RPC dùng DONEINPROC có số hàng, RETURNSTATUS bằng 0 rồi DONEPROC. Qua hai test `fixture_bytes_and_packet_boundaries` trên cả G6 và bản G5 `316658d` khi dùng chung phần kiểm thử mới. Bảng tính cả header TDS, trước lớp TLS.

| Id | Số hàng | Số gói | SQLBatch (byte) | RPC (byte) |
|---|---:|---:|---:|---:|
| Rỗng | 0 | 1 | 59 | 77 |
| 1 | 1 | 2 | 74 | 92 |
| 1–256 | 256 | 3 | 7.755 | 7.773 |
| 257–512 | 256 | 3 | 8.011 | 8.029 |
| 2.305–2.501 | 197 | 3 | 6.576 | 6.594 |
| 1–1.000 | 1.000 | 9 | 30.869 | 30.887 |
| 1.001–2.000 | 1.000 | 10 | 33.131 | 33.149 |
| 2.001–2.501 | 501 | 6 | 16.632 | 16.650 |

### A6.2 · Từ chối và lỗi giữa trang

[PageChecks.cs](../../tests/clients/dotnet/PageChecks.cs) và [bộ chạy của D](../../tests/g6_lab.py) đã thử trên PostgreSQL 17.12 tạm và SqlClient 6.1.8. Trang rỗng giữ đủ Id và Name. TOP 0, cỡ 1.000, tham số đảo, lặp khác hoa thường, khoảng có cận NULL và giá trị thay đổi trên một phiên đều trả đúng.

- **REJ-06** thử 22 yêu cầu bị từ chối, gồm `LIMIT ALL` và sai giá trị sau lần gọi hợp lệ. Cả 22 trả 50001. Hai câu đối chứng trước và sau trên cùng phiên tạo đúng hai lần thực thi và ba hàng. Bộ kiểm tra log chỉ bỏ qua nguyên dòng chẩn đoán cố định `Unsupported SELECT feature` kèm hai mã số phiên và yêu cầu.
- **CAN-06** thử lỗi UTF-16 ở Id 4. Trang đầu ghi nhận mốc 2. Trang sau chỉ đọc được Id 3 rồi nhận 50002. Client giữ mốc 2 và bỏ trang dở. Với 1.001 hàng, SQLBatch không TOP và TOP hằng 1.001 trả 50002 sau đúng 1.000 hàng. D xác minh cả ba kết nối đều đóng.

### A6.3 · Kiểm tra hủy và bàn giao

[tests/g4.py](../../tests/g4.py) gọi hai ca Rust chạy riêng trên PG có TLS. Giữ CAN-04 và thêm `stream::tests::postgres_stalled_page` cho CAN-06. Lượt mới dùng TOP 900 sau Id 3, chờ khóa tại Id 850 trong lúc ghi TLS đã bị chặn sau hàng đầu. Phiên SqlClient khác đọc trang giảm dần Id 3 và 2 trước và sau khi hủy. Trường hợp ghi dở phải đóng kết nối và không nối thêm ACK. Quan sát trực tiếp phiên và khóa trong PG.

Bảng 900 hàng ban đầu khiến PG sắp xếp toàn bộ trước khi trả hàng. Chỉ ở ca hủy này, dùng 25.000 hàng và chỉ mục `customer_id ASC NULLS FIRST` để có Index Scan. Không dùng chỉ mục đó trong phép đo tốc độ. Lượt thử riêng đạt 0,132 giây với ATTENTION và 0,205 giây với ngắt kết nối. Trên [SHA ghép](../evidence/g6/22b6e86/lab-20261223/checks.log), hai thời gian tương ứng là 0,109 và 0,105 giây. D xác nhận các trường hợp TLS sai riêng theo [tiêu chí](../g6/acceptance.md).

```sh
cargo test --locked -p posql-tds -p posql-server --all-targets
cargo clippy --locked -p posql-tds -p posql-server --all-targets -- -D warnings
python3 tests/g4.py
```

Đã đạt 23 test TDS và 11 test thường của server. Clippy đạt. C đối chiếu phiên, khóa và hủy trong PG. D giữ bộ thử `g6_lab.py`, ghi lại các thời gian trên bản ghép và theo dõi p99 cùng A. Nếu thay cách gửi gói, chạy lại bảng byte, kiểm tra 50001 và 50002, rồi xác nhận hủy trước khi đo tải. Khi quay lui, dừng mẫu TOP tham số ở client và mở phiên mới trên G5.

## Bàn giao G5

**23-12-2026 · A5 · Đã ghép trên `87487c0`.** Phạm vi là [Customers](b-compiler.md) trong lab, hợp đồng v0.4. So với [G4](https://github.com/OrgGem/posql/commit/753cbb18b086a13251af773b3f97837cd030e13e) tại `753cbb1`, ứng viên A sửa bộ ghi UTF-16 và bổ sung chẩn đoán tùy chọn. Xem [kết quả tích hợp](../g5/results.md) và [bằng chứng CAN-05](../evidence/g5/87487c0/lab-20261223/checks.log). Staging vẫn mở.

**CHG-003 · A và D.** [Đề nghị ghép bộ đếm nội bộ](../contracts.md#chg-003--chẩn-đoán-nội-bộ-g5) bổ sung lifetime khi khai báo tường minh kiểu writer. Giữ lời gọi tạo writer, hình dạng token và hợp đồng v0.4. D đối chiếu trên cả SQLBatch và RPC, có và không có chẩn đoán.

### A5.1 · Đo thời gian và kiểm tra byte TDS-05

Chỉ đặt `POSQL_PROFILE=1` khi chẩn đoán riêng trong lab. Mặc định tắt, không lấy thêm mốc đồng hồ trong vòng lặp hàng. Dùng `session` và `request` để ghép hai dòng stderr của cùng yêu cầu. Thời gian theo µs, không ghi SQL, giá trị hay thông tin đăng nhập.

| Dòng và trường | Phạm vi |
|---|---|
| `profile=compile decode_us compile_us` | Sau khi nhận đủ gói, đo giải mã thành công và lời gọi compiler riêng |
| `profile=tds rows packets bytes` | Chỉ ghi sau khi gửi thành công toàn bộ kết quả. Mỗi gói tương ứng một lần `write_all`. Số byte gồm header TDS, chưa qua TLS |
| `first_us total_us` | Từ lúc bắt đầu `pump` sau compile tới khi ghi và flush xong hàng đầu, rồi tới khi flush xong token cuối. Loại `rows=0` khỏi thống kê hàng đầu dù log ghi `first_us=0` |
| `encode_us write_us` | Tổng thời gian mã hóa các ROW và tổng thời gian trong `write_all` cùng `flush` trên TLS, gồm cả thời gian chờ |
| `row_wait_us` | Từ đầu hoặc sau lần chuyển hàng trước đến mỗi lần nhận hàng. Gồm thời gian chạy executor PostgreSQL cùng task. Không tính khoảng sau hàng cuối chờ COMMIT |

Các khoảng chờ có thể trùng với thời gian của C. Không cộng mốc PG và TDS, không suy ra số bản ghi TLS từ số gói TDS. Chỉ số ở server khác đồng hồ SqlClient của D. Tắt chẩn đoán khi xét [hồ sơ dài](../g5/benchmark.md).

[Kiểm thử bộ ghi](../../crates/posql-tds/src/response.rs) so từng byte của metadata, 256 hàng, token kết thúc và cờ EOM. SQLBatch có 38 byte metadata, 7.680 byte ROW, 13 byte DONE và 3 header 8 byte. Ba gói lần lượt 53, 4.096, 3.606 byte. RPC có DONEINPROC, RETURNSTATUS và DONEPROC, nâng gói cuối lên 3.624 byte. Cả hai gửi gói đầu ngay sau hàng đầu.

### A5.2 · Thử riêng bộ ghi

Giả thuyết là ghi trực tiếp từng đơn vị UTF-16 vào bộ đệm rồi điền độ dài sẽ giảm chi phí duyệt chuỗi. Thử riêng 256 hàng trong bộ nhớ trước khi thêm chẩn đoán. Ở lượt đầu, G4 mất 22.509 ns mỗi phản hồi, `flat_map` một lượt mất 24.359 ns, thêm nhánh ASCII mất 11.810 ns, vòng lặp `put_u16_le` mất 8.012 ns. Lượt đảo thứ tự có nhiễu, G4 lên 49.579 ns và vòng lặp lên 13.760 ns. Chọn vòng lặp đơn giản để kiểm tra tiếp hai chiều với TLS. Dừng sau tối đa 51 đơn vị mã, từ chối nếu vượt 50 và hoàn tác toàn bộ hàng lỗi. Giữ kiểm tra cột và cách đóng gói của G4.

Bảng sau đo [ví dụ Release](../../crates/posql-tds/examples/response_bench.rs) với phiên bản cuối của A và ví dụ giống hệt trên G4. Thứ tự G4, A, A, G4. Đơn vị ns/phản hồi. Mỗi ô là trung vị bảy lần đo trung bình theo nhóm sau khi bỏ nhóm làm nóng. Với 256 hàng, mỗi nhóm gồm 972 phản hồi trong bộ nhớ hoặc 63 qua TLS 1.2 trên kênh hai chiều giới hạn 4.096 byte. Đường TLS gồm đọc và đối chiếu byte trên cùng tiến trình, bắt tay một lần trước khi đo.

| Đường | Hàng | Byte TDS | G4 lần 1 | A lần 1 | A lần 2 | G4 lần 2 |
|---|---:|---:|---:|---:|---:|---:|
| Bộ nhớ | 0 | 59 | 287 | 155 | 150 | 151 |
| Bộ nhớ | 1 | 74 | 271 | 184 | 178 | 170 |
| Bộ nhớ | 16 | 473 | 1.460 | 629 | 588 | 1.311 |
| Bộ nhớ | 256 | 7.755 | 23.726 | 7.267 | 7.096 | 22.212 |
| Bộ nhớ | 1.000 | 30.869 | 93.635 | 27.523 | 27.673 | 93.397 |
| TLS | 0 | 59 | 1.533 | 1.516 | 1.561 | 1.540 |
| TLS | 1 | 74 | 3.009 | 2.876 | 2.908 | 2.726 |
| TLS | 16 | 473 | 6.007 | 4.724 | 4.770 | 5.645 |
| TLS | 256 | 7.755 | 39.747 | 20.286 | 18.795 | 36.056 |
| TLS | 1.000 | 30.869 | 142.753 | 80.984 | 75.616 | 142.792 |

Ở 256 hàng cả hai lượt qua TLS đều giảm 17–20 µs. Kết quả 0–1 hàng dao động. Phép đo cô lập không có PostgreSQL, TCP hay SqlClient, chưa đủ để kết luận PERF-05. Tái hiện từ thư mục gốc, dùng chứng chỉ tạm của lab. Khi chạy trên checkout G4, chép cùng tệp `examples/response_bench.rs` vào crate TDS và dùng thư mục build riêng.

```sh
cargo run --locked --release -p posql-tds --example response_bench
PYTHONPATH=tests python3 - <<'PYBENCH'
from pathlib import Path
from subprocess import run
from tempfile import TemporaryDirectory
from smoke import certs, lab_env
with TemporaryDirectory() as folder:
    root = Path(folder)
    env = lab_env() | certs(root) | {"SSL_CERT_FILE": str(root / "ca.pem")}
    run(["cargo", "run", "--locked", "--release", "-p", "posql-tds",
         "--example", "response_bench", "--", "--tls"], env=env, check=True)
PYBENCH
```

### A5.3 · Giữ đường hủy và bàn giao

Chưa có bằng chứng cần đổi cách lấy hàng. Giữ cửa sổ tám hàng, giới hạn gói 4.096 byte, nhánh đọc ATTENTION hoạt động cả lúc chờ ghi và quy tắc đóng khi gói dở. [Test ở server](../../crates/posql-server/src/stream.rs) so byte giữa bật và tắt chẩn đoán với executor giả cho tập rỗng, 1.000 hàng và lỗi muộn 50002 sau 1.000 hàng. Test bộ ghi xác nhận 25 ký tự ngoài BMP hợp lệ, 26 ký tự bị từ chối, kể cả trường hợp ngắt giữa cặp surrogate sau 49 ký tự ASCII.

- `cargo test --locked -p posql-tds -p posql-server --all-targets` đạt 21 test TDS và 11 test server, gồm ATTENTION và ngắt kết nối lúc ghi TLS bị chặn. Ca `postgres_stalled_tls` đã chạy trên PostgreSQL thật trong `python3 tests/g4.py`. Clippy cùng phạm vi với `-D warnings` đạt.
- **Kết quả tích hợp.** CAN-05 đạt với 178 ms cho ATTENTION và 105 ms cho ngắt kết nối. Tại 256 hàng, 708/708 lần đo chi tiết đều ghi đúng 7.755 byte và 3 gói. [Chỉ thay A](../evidence/g5/87487c0/lab-20261223/onlyA/trials.jsonl) giảm CPU 1,6–4,8% ở ba lượt ngắn. P95 tại client dao động trong mức nhiễu, không quy mức giảm của bản ghép cho riêng bộ ghi.
- **Khi thay bộ ghi, C/D** chạy CAN-05 với TLS hai chặng, xác nhận cả hai đường hủy dưới 3 giây và phiên thứ hai đọc được. Chạy riêng TLS sai. **B/D** đối chiếu ROW-05 và TDS-05 bằng driver, gồm 1.001 hàng với và không có TOP. **D** xét TAIL-05, OPS-05 và các tiêu chí còn lại trên bản ghép. Nếu sai byte, chậm hàng đầu quá ngưỡng hoặc hủy lỗi, dừng ứng viên và mở lại phiên mới trên G4 theo BACK-05. Không phát lại câu lệnh đang trả dở.

## Kế hoạch G4

Đã triển khai kiểm soát TDS và hủy khi ghi bị chặn trong lab. Chờ D xác nhận Q-01 và nghiệm thu trên staging.

1. **A4.1 · Tuần 1 · TDS-04.** A phụ trách giao thức và phiên, cùng D giải quyết Q-01. Nhận phiên bản driver, cấu hình TLS, đăng nhập và lệnh khởi tạo đã lọc. Ghi hồ sơ vào `docs/contracts.md` và ca tái hiện tại `tests/clients/dotnet/`. Đạt khi client hợp lệ đọc được dữ liệu, còn chứng chỉ sai tên và database ngoài quyền đều bị từ chối.
2. **A4.2 · Tuần 2–3 · CAN-04.** Theo hồ sơ A4.1, kiểm tra giới hạn gói, xác thực và quyền chỉ đọc trong `crates/posql-tds/`. Phối hợp C hủy lệnh PG qua TLS tại `crates/posql-server/src/stream.rs` khi client ngừng đọc. Phải dừng lệnh đúng hạn, gửi ACK khi an toàn hoặc đóng phiên nếu ghi dở, giữ phiên khác độc lập và tránh lộ bí mật trong log.
3. **A4.3 · Tuần 4–6 · OPS-04.** Sau CAN-04, áp dụng ngân sách kết nối và thời hạn đã duyệt ở `crates/posql-server/src/main.rs`. Diễn tập trên staging việc từ chối phiên vượt trần, dừng nhận phiên mới và giải phóng phiên cũ đúng hạn. Giao D log đã lọc, số phiên và thời gian đo để ghi nhận trong `docs/evidence/g4/`. Nếu rò dữ liệu, còn lệnh PG quá hạn hoặc vượt trần, dừng thử và khôi phục cấu hình trước đó.

## Bàn giao G4

**21-12-2026 · A4 · 2da85b7 · v0.4 · Customers.** `posql-tds` kiểm tra PRELOGIN có TLS, tắt MARS, giới hạn gói 4.096 byte và kiểm tra vị trí, độ dài các trường đăng nhập. `crates/posql-server/src/stream.rs` theo dõi kênh điều khiển suốt 10 giây tối đa của lần truyền kết quả, kể cả khi ghi TLS bị chặn.

- Khi hủy, mất kết nối hoặc quá hạn, dừng đọc hàng và gửi yêu cầu hủy đúng phiên PG. Đọc phần còn lại của gói ATTENTION, gửi hủy PG và gửi ACK có hạn riêng 1 giây mỗi bước. Nếu đang ghi dở, đóng phiên ngay sau bước hủy PG, không nối token vào gói dở. Chỉ gửi `DONE_ATTN` khi còn đồng bộ. ACK xác nhận đã nhận ATTENTION. Kiểm tra `pg_cancel_sent`, `cause`, `write_pending` và đối chiếu `pg_stat_activity` để xác nhận việc dọn lệnh. Luôn đóng phiên sau hủy.
- Tái hiện bằng `cargo test --locked -p posql-server -p posql-tds`. Trong 6 ca chạy độc lập ở `stream::tests`, ca TLS 1.2 dùng OpenSSL tạo chứng chỉ tạm trong bộ nhớ. Kênh 256 byte khiến ghi TLS thực sự chờ. Chỉ sau khi `poll_write` trả `Pending`, client mới gửi ATTENTION hoặc ngắt kết nối. Hai trường hợp đều gọi hủy một lần. Bộ kiểm thử này mô phỏng phía PG.
- 19 test TDS và 10 test server đạt, gồm từ chối thông tin cấu hình vượt 128 đơn vị mã UTF-16 trước khi mở listener. `python3 tests/smoke.py` và `python3 tests/g4.py` xác nhận TDS-04, xoay CA, CAP-04 và OPS-04 trên lab. Khi chờ khóa thật, PG nhận hủy qua TLS, dọn xong trong 126 ms và phiên thứ hai đọc được. Xem [bằng chứng](../g4/results.md).
- **CAN-04 · Bổ sung ở `f9c76b8`.** `tests/g4.py` tự chạy ca Rust thứ bảy `postgres_stalled_tls` sau khi tạo PG tạm có TLS và đặt khóa tư vấn trên đường đọc. Thử riêng ATTENTION và ngắt kết nối khi cả ghi TLS lẫn đọc PG đang bị chặn. Phiên SqlClient thứ hai kiểm tra đọc trước và sau tín hiệu ngắt. Bản kiểm thử này đo được 276 ms với ATTENTION và 268 ms khi mất kết nối, đều trong hạn 3 giây của lab. Lần chạy Cargo thông thường loại ca này vì phụ thuộc fixture của Python.
- **Tiếp nhận.** D gửi hồ sơ khởi tạo và xác thực Q-01. A cùng C kiểm tra lại CAN-04 trên mạng đích với đường ghi TLS bị chặn, PG thật và tải đồng thời. Xác nhận mốc ghi chờ, thời gian hủy, đóng khi gói dở và quyền mở phiên mới theo Q-04. Giữ riêng hai kịch bản ATTENTION và mất kết nối.

### Lịch sử G3

**21-12-2026 · A3 · Đã nghiệm thu trong lab · v0.3 · TDS 7.4.** `ResponseWriter` trong `crates/posql-tds/src/response.rs` gửi ngay hàng đầu tiên. Các hàng sau được ghép vào gói tối đa 4.096 byte. Bộ đệm chỉ giữ phần gói chưa gửi và một token giới hạn theo schema, tối đa 32 cột. Chỉ gói cuối bật EOM.

- SQLBatch và RPC dùng cùng `DONE_ATTN` khi hủy. Sau lỗi do backend, gateway gửi `ERROR` và `DONE` hoặc `DONEPROC` với cờ lỗi, kể cả khi đã trả một phần dữ liệu. Khi lỗi ghi hoặc timeout ngay giữa gói, đóng kết nối để tránh mất đồng bộ.
- `cargo test --locked -p posql-tds` đạt 15 test, trong đó 6 test của bộ ghi kiểm tra tập rỗng, phân gói, ACK khi hủy, lỗi từng phần, giới hạn cột và ngắt kênh. Clippy không có cảnh báo.
- D xác nhận SES-01 và ERR-02 qua SqlClient trong [ma trận](../acceptance.md). Không dùng lại phiên đã hủy, cần kết nối lại. Sau khi hủy, phiên khác đọc đúng dữ liệu và PG không còn lệnh chờ khóa. Bài kiểm tra hết hạn riêng xác nhận 50002 sau khoảng 5 giây.
- **Bàn giao cho A và D.** Tái hiện bằng `python3 tests/smoke.py`. Kiểm tra `pg_cancel_sent=true`, lần đọc của phiên còn lại và kết quả kiểm tra dọn phiên. Bắt đầu tại `crates/posql-server/src/stream.rs` nếu cần xử lý hủy khi bộ ghi TLS bị chặn. Hiện ACK có thể trễ hoặc không đến nếu phải đóng kết nối do quá hạn. Trước khi mở rộng hồ sơ client, D cung cấp thiết lập thật theo Q-01. A kiểm tra lại gói khởi tạo, ATTENTION và cách client kết nối lại.

### Bàn giao trước

**21-12-2026 · PoC Rust · hợp đồng v0.2.** TDS 7.4 và TLS 1.2 qua SqlClient đã chạy. SQLBatch nhiều gói dùng trạng thái 0x04 và sp_executesql dùng cờ 0x02. Lỗi 50001 cho phép đọc tiếp, 50002 đóng phiên.

Bằng chứng từ `cargo test --workspace --locked` và `python3 tests/smoke.py`. Xem [ma trận](../acceptance.md) và [bảng điều phối](../status.md). Ghi lần cập nhật mới ở trên theo [mẫu bàn giao](../coordination.md).
