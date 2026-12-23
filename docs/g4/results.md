# G4 · Kết quả kiểm thử Customers

**Bốn luồng đã ghép trong lab.** Đạt 50/50 unit test Rust, một ca Rust tích hợp với PostgreSQL, 16 ca hồi quy qua SqlClient và 9/9 cặp đo tải. Cả bốn biến thể đọc Customers cho kết quả đúng trên binary và image Docker.

**Chênh lệch p95 lớn nhất là 2,899 ms** với truy vấn một hàng, dưới ngưỡng 10 ms. Với truy vấn 256 hàng ở 10 phiên, p95 qua gateway là 18,394–21,505 ms, so với 3,942–6,206 ms khi đọc trực tiếp. Cần đo riêng thời gian kiểm tra catalog, truyền hàng và xử lý phía driver trước khi tối ưu.

**Staging còn mở.** Đang chờ xác nhận ứng dụng, schema và ngưỡng vận hành theo [Q-01, Q-03 và Q-04](inputs.md). Chưa nghiệm thu 11 ca trên staging hay cấp lưu lượng thật. Không tải hoặc chạy SQL Server. Mọi phép đối chiếu dùng dữ liệu tổng hợp và kỳ vọng của [bộ Customers](workload.md).

## Phiên bản kiểm tra

| Thành phần | Giá trị |
|---|---|
| Mốc 21-12-2026 UTC | [Kế hoạch trên main](https://github.com/OrgGem/posql/commit/8051fc822e52878742a4214cb65549b46969392f) · triển khai cục bộ `aeb5921` · bản kiểm thử `2da85b7d8c9824a7274d0e6681fd2763067232f3` |
| Bộ thử bổ sung | `f9c76b8ace370e56b92d9ab227b6e9e914efaa1f` chỉ sửa `tests/g4.py` và phần `#[cfg(test)]` của `stream.rs`. Mã nguồn thực thi gateway và bài đo tải không đổi. Hai lần build có ID image riêng |
| Phụ trách | [A4](../streams/a-tds.md) giao thức · [B4](../streams/b-compiler.md) compiler · [C4](../streams/c-postgres.md) PostgreSQL · [D4](../streams/d-integration.md) chạy tích hợp và lưu bằng chứng |
| Môi trường | Linux, Rust 1.95.0, .NET SDK 10.0.405, Microsoft.Data.SqlClient 6.1.8, PostgreSQL 17.12 trong container tạm |
| Hợp đồng | [v0.4](../contracts.md), `customers-v1`, TDS 7.4, TLS 1.2, một kết nối PG cho mỗi phiên, không MARS hay pooling |
| Image thử chính | ID cục bộ `sha256:5f2a283e4171e314aab3d1dc127313aeba2be45ec7b7fd9f1909bd1258f2bf13`, 22.082.465 byte, UID và GID 65532. Chưa có digest manifest trên registry |

## Kiểm tra lại sau khi bổ sung CAN-04

Từ checkout sạch `f9c76b8`, D chạy lại 50 unit test, Clippy, định dạng, build, SQL tham chiếu, 16 ca qua SqlClient, các kịch bản G4 và kiểm tra Docker. Image dựng lại có ID cục bộ `sha256:35f459d69ef286deecee4932b82d08a8c056ef3268dedc0d0ae86f2ebfe3066e`. Replay cả bốn biến thể qua image và PG có TLS đạt. BACK-04 khôi phục sau 1,563 giây. Các thời gian ở bảng bên dưới thuộc lần đo gốc, trừ CAN-04. Xem `docs/evidence/g4/f9c76b8/tests.log` và `image.log`.

Hồ sơ tải ngắn mặc định trên `f9c76b8` đạt 9/9 cặp, với 1 giây làm nóng và 4 giây đo mỗi đường. Chênh lệch p95 của truy vấn nhỏ tối đa 7,885 ms, không còn phiên thừa. Xem `docs/evidence/g4/f9c76b8/load.json`. Phần phân tích tải dài dùng riêng số liệu của `2da85b7`.

## Đối chiếu 11 ca với bằng chứng lab

Các tệp trong bảng thuộc `docs/evidence/g4/2da85b7/`, trừ ca CAN-04 bổ sung được ghi riêng ở `docs/evidence/g4/f9c76b8/`. Phạm vi đạt của mỗi dòng chỉ gồm phép thử được mô tả. Dùng [ma trận nghiệm thu](acceptance.md) khi có môi trường staging.

| Mã · phụ trách | Kết quả đã quan sát | Bằng chứng và phần cần xác nhận tiếp |
|---|---|---|
| CI-04 · D | Checkout sạch qua fmt, Clippy, test, build client theo lockfile, PG cơ sở và SQL tham chiếu. Actionlint 1.7.9 đạt. Hai cách build image qua kiểm tra cấu hình, thiếu CA, filesystem chỉ đọc và SIGTERM. Image chính chạy replay qua PG có TLS | `tests.log`, `image.log`, `offline.log`. Khi đo tại lab, chưa chạy CI trên GitHub. Xem lần chạy [GitHub Actions cho G4](https://github.com/OrgGem/posql/actions/runs/51260398405) sau khi push. Chưa duyệt image theo chính sách phát hành |
| TDS-04 · A/D | Sai tên chứng chỉ, sai tài khoản hoặc database bị từ chối. Sau xoay CA, client chỉ tin CA cũ không mở được phiên, client dùng CA mới đọc thành công. LOGIN7 vượt 128 đơn vị mã UTF-16 bị từ chối | `tests.log` · NET-02 và TDS-04. Cần driver và lệnh khởi tạo của ứng dụng |
| PG-TLS-04 · C/A | Đọc, probe và hủy dùng cùng chính sách TLS. Hủy hợp lệ hoàn tất trong 126 ms. Ba cấu hình không hợp lệ bị từ chối, không gửi hủy qua đường rõ và không còn phiên thừa | `tests.log` · bốn cấu hình ở bảng dưới. Kiểm tra lại với CA, mạng và thời hạn vận hành |
| SQL-04 · B/D | 13 test compiler. Qua driver, tám yêu cầu bị từ chối không làm tăng số lượt thực thi. Đã kiểm tra bind đảo thứ tự, cận NULL và biên 50 đơn vị mã UTF-16 | `tests.log` · SQL-04. B cần danh mục SQL và tham số Q-01 |
| MAP-04 · B/C | Lệch kiểu SortKey, mất khóa chính hay cấp dư quyền UPDATE cấp cột đều chặn đọc. Khôi phục rồi đọc được. Bảng con có Id trùng không thêm hàng vào kết quả | `tests.log` · SES-02 và MAP-04. Cần kiểm tra quyền, collation, RLS và độ mới theo Q-03 |
| CAN-04 · A/C | Đã ghép ghi TLS bị chặn với PG thật chờ khóa, thử ATTENTION và ngắt kết nối riêng. Phiên SqlClient thứ hai vẫn đọc được | `../f9c76b8/tests.log` · CAN-04. Tái kiểm tra với client và tải trên mạng đích |
| CAP-04 · C/A | Hai gateway với trần 2 phiên mỗi bên. Số phiên đọc được giữ lần lượt 0 → 1 → 2 → 3 → 4 → 3 → 2 → 1 → 0. Phiên vượt trần bị từ chối, chỗ trống dùng lại được | `tests.log` · CAP-04. Cần tính cả probe, hủy và số replica theo Q-04 |
| APP-04 · D/B | 4/4 biến thể đọc khoảng, gồm cận NULL và kiểm tra SortKey, khớp kỳ vọng qua SqlClient ở binary và image | `tests.log`, `image.log`. Cần dữ liệu đối chiếu độc lập và xác nhận chủ ứng dụng |
| LOAD-04 · D/C | LOAD-01 đạt 9/9 cặp trên lab. Chưa đo ba đường truy cập trên staging | `load.json`, `load.log`. Cần tải đích, đường cũ, giới hạn bộ nhớ và ngưỡng theo Q-04 |
| OPS-04 · D/A | Đã kiểm tra live, ready, số truy vấn, histogram, đếm lỗi gửi hủy, đọc bí mật từ tệp, phục hồi đăng nhập PG và rút phiên. Khi nhận SIGTERM, phiên cũ tiếp tục đọc, phiên mới bị từ chối | `tests.log`, `image.log` · [hướng dẫn vận hành](operations.md). Cần cảnh báo thực tế, người trực và hạn phục hồi |
| BACK-04 · D | Sau khi role thử bị đặt NOLOGIN và readiness trả 503, đường cũ đọc được sau 3,312 giây, còn 0 phiên thử. Đã kiểm tra thêm tình huống thu hồi SELECT | `tests.log` · BACK-04 và rollback. Hai cấu hình cùng binary. Cần diễn tập phục hồi bản khác phiên bản và tuyến thật |

## Đường hủy và trạng thái phiên

Hai phiên ban đầu đều dùng TLS hợp lệ. Đổi cấu hình PG trước lúc gửi hủy khiến kết nối hủy mới phải kiểm tra lại danh tính. Mỗi ca thử xác minh phiên còn lại vẫn đọc được, kết thúc lệnh đang chờ và đếm phiên sau dọn dẹp. Với mỗi cấu hình sai, lần mở mới cũng bị từ chối, `/ready` trả 503 và `/live` vẫn trả 200.

| Cấu hình PG | Gửi hủy | Thời gian đến khi dọn xong | Phiên còn lại sau ca |
|---|---|---:|---:|
| Đúng tên và CA | Thành công | 126 ms | 0 |
| CA không tin cậy | Từ chối | 5.305 ms | 0 |
| Sai tên | Từ chối | 5.214 ms | 0 |
| PG tắt TLS | Từ chối | 5.201 ms | 0 |

Ba lỗi xác minh có chủ đích đều làm tăng bộ đếm lỗi gửi hủy. Khi đó PG có thể giữ lệnh đến `statement_timeout` 5 giây. Đường lab mặc định ở SES-01 đo được 53 ms khi hủy chủ động và 5.026 ms khi để hết hạn. Các con số ghi lại từng lần thử, chưa đủ để cam kết thời gian khôi phục.

Thử ghi chậm dùng kênh 256 byte. Chỉ gửi ATTENTION hoặc ngắt kết nối sau khi thao tác ghi TLS thực sự báo chờ. Khi đã ghi một phần gói, gateway hủy rồi đóng, không nối ACK vào gói dở. Nếu còn đồng bộ, trả DONE_ATTN trước khi đóng. ACK không xác nhận PG đã dừng.

### CAN-04 · Ghi TLS và đọc PG cùng chờ

Bộ thử bổ sung ở `f9c76b8` dùng kênh TLS có giới hạn nói trên và phiên PostgreSQL thật có TLS. Chính sách RLS tạm làm câu SELECT dừng ở Id 850 để chờ khóa do tiến trình quan sát giữ. Bộ thử xác minh đồng thời `poll_write` đang chờ và `pg_blocking_pids` chứa đúng tiến trình giữ khóa. Sau đó, một client SqlClient khác đọc trên gateway trong khi phiên thứ nhất chưa được giải tỏa. Gửi tín hiệu ngắt, kiểm tra dọn phiên trong hạn 3 giây của lab và đọc lại qua client thứ hai. Số phiên sau khi đóng cả hai về 0.

**Kết quả đồng thời.** Thời gian từ tín hiệu ngắt đến khi kiểm tra còn đúng phiên độc lập là 276 ms với ATTENTION và 268 ms với ngắt kết nối. Trong cả hai ca, `write_pending=true` và `pg_cancel_sent=true`. Client độc lập vẫn đọc thành công. Không có yêu cầu ghi dữ liệu từ client.

Đường truyền bị chặn được tạo ở lớp ghi kết quả Rust để kiểm soát dung lượng bộ đệm một cách lặp lại. Ca này chưa mô phỏng được mọi đặc điểm mạng của client đích. Cần đo lại theo Q-04.

## LOAD-01 · Đo tải trong lab

**Đạt 9/9 cặp đo.** Chênh lệch p95 cao nhất của truy vấn nhỏ là 2,899 ms ở 10 phiên, lượt 3. Cả chín lượt đều trong ngưỡng 10 ms của G3. Đã kiểm tra 2.161.782 truy vấn qua gateway và 7.969.448 truy vấn trực tiếp trong các cửa sổ đo. Không có lỗi ngoài dự kiến, sai dữ liệu hay phiên đọc còn lại sau mỗi đường đo. RSS cao nhất của tiến trình gateway là 12.768 KiB.

Bản Release chạy ở 1, 5, 10 phiên. Mỗi mức có ba lượt, đảo thứ tự hai đường ở lượt hai. Mỗi đường làm nóng 60 giây rồi đo 300 giây. Tổng thời gian theo cấu hình là 108 phút, chưa kể chuẩn bị và dọn dẹp. Mỗi phiên xen kẽ `SELECT 1` và đọc 256 hàng theo Id. Hai client đều đối chiếu giá trị và metadata.

**Cách đọc bảng.** Mỗi bộ ba là p50 / p95 / p99 tính theo ms, theo thứ hạng gần nhất trên tất cả mẫu cùng loại và cùng lượt. Cột n là số mẫu **mỗi loại** ở từng đường. Chênh lệch là p95 qua gateway trừ p95 trực tiếp của truy vấn nhỏ. Không lấy trung bình các phân vị.

| Phiên · lượt | Đường | n | Một hàng | 256 hàng | Chênh p95 |
|---|---|---:|---|---|---:|
| 1 · 1 | PG | 194.385 | 0,469 / 1,563 / 3,404 | 0,688 / 1,869 / 3,835 | — |
| 1 · 1 | PoSQL | 47.512 | 0,932 / 2,920 / 5,600 | 4,212 / 9,613 / 16,804 | 1,357 |
| 1 · 2 | PG | 164.465 | 0,537 / 2,098 / 4,102 | 0,769 / 2,473 / 4,628 | — |
| 1 · 2 | PoSQL | 41.471 | 1,030 / 3,647 / 6,841 | 4,583 / 11,886 / 20,505 | 1,549 |
| 1 · 3 | PG | 175.970 | 0,499 / 1,942 / 3,927 | 0,724 / 2,293 / 4,363 | — |
| 1 · 3 | PoSQL | 48.292 | 0,936 / 2,749 / 5,365 | 4,234 / 9,106 / 15,247 | 0,807 |
| 5 · 1 | PG | 484.420 | 1,125 / 2,701 / 5,065 | 1,467 / 3,213 / 5,778 | — |
| 5 · 1 | PoSQL | 134.269 | 2,030 / 4,616 / 8,137 | 7,845 / 14,416 / 24,537 | 1,915 |
| 5 · 2 | PG | 454.715 | 1,145 / 3,111 / 5,853 | 1,495 / 3,662 / 6,626 | — |
| 5 · 2 | PoSQL | 132.113 | 2,102 / 4,603 / 7,742 | 8,097 / 14,077 / 22,293 | 1,492 |
| 5 · 3 | PG | 491.045 | 1,096 / 2,730 / 5,305 | 1,436 / 3,246 / 5,993 | — |
| 5 · 3 | PoSQL | 127.366 | 2,143 / 4,987 / 8,807 | 8,274 / 15,322 / 25,427 | 2,257 |
| 10 · 1 | PG | 595.338 | 1,751 / 5,463 / 8,982 | 2,145 / 6,206 / 10,167 | — |
| 10 · 1 | PoSQL | 179.340 | 3,223 / 6,861 / 11,326 | 11,724 / 20,277 / 33,046 | 1,398 |
| 10 · 2 | PG | 656.452 | 1,641 / 4,793 / 8,151 | 2,022 / 5,447 / 9,233 | — |
| 10 · 2 | PoSQL | 174.544 | 3,296 / 7,249 / 12,019 | 12,000 / 21,505 / 35,066 | 2,456 |
| 10 · 3 | PG | 767.934 | 1,489 / 3,399 / 6,240 | 1,848 / 3,942 / 6,984 | — |
| 10 · 3 | PoSQL | 195.984 | 3,013 / 6,298 / 10,052 | 10,972 / 18,394 / 28,590 | 2,899 |

### Tài nguyên của từng lượt

Thời gian mở tính từ lúc tạo tiến trình client đến khi mọi kết nối đã mở. Thông lượng xấp xỉ tính theo thời gian đã đặt, gồm cặp truy vấn cuối có thể vượt mép cửa sổ đo. CPU là tổng giây xử lý của tiến trình gateway, gồm cả làm nóng. RSS lấy theo đỉnh vòng đời của gateway mới ở từng lượt.

| Phiên · lượt | Mở PG / PoSQL (ms) | Truy vấn/s PG / PoSQL | CPU (giây) | RSS (KiB) |
|---|---:|---:|---:|---:|
| 1 · 1 | 14,150 / 764,550 | 1295,900 / 316,750 | 92,030 | 11.156 |
| 1 · 2 | 39,710 / 613,370 | 1096,430 / 276,470 | 89,380 | 11.128 |
| 1 · 3 | 51,210 / 765,010 | 1173,130 / 321,950 | 93,490 | 10.940 |
| 5 · 1 | 40,030 / 604,740 | 3229,470 / 895,130 | 215,520 | 11.832 |
| 5 · 2 | 44,590 / 558,030 | 3031,430 / 880,750 | 216,530 | 11.624 |
| 5 · 3 | 62,150 / 815,170 | 3273,630 / 849,110 | 215,660 | 12.000 |
| 10 · 1 | 66,260 / 1365,080 | 3968,920 / 1195,600 | 265,620 | 12.512 |
| 10 · 2 | 58,410 / 700,660 | 4376,350 / 1163,630 | 263,820 | 12.768 |
| 10 · 3 | 75,050 / 593,480 | 5119,560 / 1306,560 | 266,650 | 12.564 |

Đối chứng dùng tokio-postgres. Đường PoSQL dùng SqlClient và TLS ở phía TDS. Chặng PG ở cả hai đường dùng loopback không TLS. Kết quả bao gồm chi phí driver, giao thức, kiểm tra schema và tải trên máy. Kiểm tra TLS tới PG dùng bộ riêng. Thử nghiệm chạy trên máy dùng chung. Một số kiểm tra bổ sung chạy trong lúc làm nóng hai lượt đầu qua gateway. Không diễn giải chênh lệch này như chi phí riêng của proxy hay kết quả LOAD-04. Số liệu gốc có trong `load.json` và `load.log`.

## Cách kiểm tra lại

1. Từ thư mục gốc, chạy `sha256sum -c docs/evidence/g4/f9c76b8/SHA256SUMS` để đối chiếu 42 tệp nguồn, lockfile, CI, cấu hình build và bộ thử. Tệp SHA256SUMS trong `2da85b7` dành riêng cho checkout gốc của lần đo.
2. Làm theo [README](../../README.md) và [SQL tham chiếu](../acceptance.md). Trong 50 test Rust có 13 compiler, 8 PostgreSQL, 10 server và 19 TDS. Các target khác và doc-test không có ca chạy. Ca Rust thứ 51 cần PostgreSQL phải chạy từ `tests/g4.py` theo [README](../../README.md). Lần chạy smoke còn đặt hai đường dẫn staging không tồn tại ở môi trường ngoài để xác minh script tự tách cấu hình lab.
3. Dùng [hướng dẫn đóng gói](../../deploy/README.md) cho image chính và bản ngoại tuyến. Trên máy lab này, build chính dùng bundle CA công khai của máy build qua BuildKit. Xác nhận image chính thực sự kết nối PG bằng TLS qua `tests/g4_image.py`. Image ngoại tuyến chỉ kiểm tra đóng gói và khởi động.
4. Trên Linux, chạy riêng `python3 -u tests/load.py --full > load.json 2> load.log`. Chỉ so sánh các lần đo tương đương môi trường. Không trỏ bộ thử vào máy đang phục vụ.

Xem [bảng điều phối](../status.md), [lịch dự kiến](../g4.md) và [quy ước nhận việc](../coordination.md) để tiếp tục.
