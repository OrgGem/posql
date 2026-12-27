# G9.6 · Kết quả từng trang trên PostgreSQL

[Giới hạn](../g9.6.md#giới-hạn-kế-hoạch-và-review) · [Các hàng dự kiến](cases.json) · [Lệnh EF Core](linq.md) · [Trình đối chiếu](recheck.py)

Ngày 27-12-2026, PostgreSQL 17.12 trả đúng **32/32 ca, 52 hàng và 8 tập rỗng**. Đã đối chiếu thêm **31 trang** thuộc bảy lần duyệt hết kết quả. Phép kiểm này xác nhận dữ liệu lab và thứ tự hàng. Khả năng dịch của gateway Rust, kết quả qua TDS và đối chứng với SQL Server phải được đánh giá riêng.

## Dữ liệu và đối số

Dùng lại [bảy bảng G9.5](../g9.5/fixture.md) qua [fixture95.install](../../tests/clients/orm/fixture95.py) với đối số mặc định. Dữ liệu gồm 9 khách, 2 vùng, 6 sản phẩm, 6 đơn, 7 dòng hàng, 8 thanh toán và 5 lần giao. Không thêm cột hoặc đổi khóa. Vẫn dùng tập ba khách riêng cho R01–R03 khi chạy lại ma trận cũ.

`cases.json` lưu đối số **logic** theo trường `params` và hàng theo thứ tự `columns`. Tất cả đối số mới đều là số nguyên. So sánh đúng thứ tự, bội số, vị trí cột và giá trị NULL, kể cả khi không có hàng. Thứ tự tham số trong RPC và việc dùng chung tham số của EF được kiểm theo [lệnh thực tế](linq.md#từ-đối-số-đến-tham-số).

| Mã | Đối số .01 đến .04 | Số hàng | Dấu hiệu cần kiểm |
|---|---|---|---|
| R35 | `(100,2) (106,1) (106,3) (106,50)` | 0, 1, 3, 7 | Lọc đơn theo n, sắp số lượng giảm, rồi mã đơn và số dòng tăng. Hai dòng cùng số lượng 2 ở đơn 101 và 106 theo đúng thứ tự |
| R36 | `(9,0,3) (9,3,3) (9,9,3) (9,11,3)` | 3, 3, 2, 0 | ORDER BY mã đơn tăng, NULL trước. Năm khách 5–9 chưa có đơn chiếm năm vị trí đầu, được phân biệt bằng mã khách |
| R37 | `(0,2) (2,2) (5,2) (6,2)` | 2, 2, 1, 0 | Tự nối theo đơn trước. Sắp mã đơn trước giảm, NULL cuối, phá hòa theo mã đơn hiện tại tăng. Trang .03 chỉ còn đơn 105 |
| R38 | `(0,2) (2,2) (4,3) (99,3)` | 2, 2, 3, 0 | Hai dòng của đơn 101 kết hợp với hai lần thanh toán thành bốn hàng. Đơn 104 không có dòng hàng, dù có ba thanh toán |
| R39 | `(1,0,2) (1,2,2) (2,0,3) (3,0,1)` | 2, 2, 2, 0 | Nhóm trước khi cắt trang. HAVING ngưỡng 2 giữ khách 1 và 2, mỗi khách có hai đơn |
| R40 | `(0,1) (1,2) (3,2) (99,2)` | 1, 2, 1, 0 | DISTINCT trước khi phân trang cho dãy NULL, 101, 102, 105. Trang .01 có một hàng `[[null]]`, trang .04 là `[]` |
| R41 | `(9,0,1) (9,1,2) (5,1,2) (3,0,2)` | 1, 2, 1, 0 | Lọc đơn có ngày giao không vượt n trước khi cắt trang. Ở n = 5, bỏ qua 101 thì còn 106 |
| R42 | `(100,0,2) (101,1,2) (101,2,3) (106,99,2)` | 2, 2, 3, 0 | Tiếp sau cặp mã đơn và số dòng, không trả lại hàng mốc. Với mốc (101,1), trang tiếp theo phải bắt đầu bằng (101,2) |

[SQL tham chiếu](recheck.py) do nhóm lab viết trực tiếp cho PG. R40 dùng một SELECT DISTINCT để đối chiếu với lớp SELECT bọc DISTINCT của EF. R41 dùng JOIN rồi DISTINCT để đối chiếu với EXISTS. R42 so sánh cặp khóa không NULL trên PG để đối chiếu với biểu thức OR và AND trong T-SQL. Ở R39, COUNT được ép về int4 cho dữ liệu nhỏ này. Ca tràn cần kiểm riêng.

## Duyệt hết kết quả

Mỗi mã chạy trong một giao dịch `REPEATABLE READ READ ONLY` với role `posql_reader`. Trình kiểm so từng trang với hai nguồn độc lập, gồm các hàng đã chốt trong JSON và lát cắt của kết quả có thứ tự khi bỏ giới hạn trang. Trường hợp R35 chỉ lấy đầu danh sách. R36–R42 còn được duyệt đến trang rỗng, mỗi trang lấy tối đa hai hàng. Nối các trang phải khớp toàn bộ kết quả, không thiếu, lặp hay đổi chỗ.

| Mã | Điều kiện cố định | Phân bố hàng theo trang |
|---|---|---|
| R36 | n = 9 | 2, 2, 2, 2, 2, 1, 0 |
| R37 | Tự nối LEFT | 2, 2, 2, 0 |
| R38 | Giữ đủ mọi tổ hợp dòng hàng và thanh toán | 2, 2, 2, 2, 1, 0 |
| R39 | n = 1 | 2, 2, 0 |
| R40 | Kể cả một nhóm NULL | 2, 2, 0 |
| R41 | n = 9 | 2, 1, 0 |
| R42 | Khởi đầu (100,0), tiếp bằng (101,2), (103,1), (105,1), (106,1) | 2, 2, 2, 1, 0 |

R36–R41 tăng `skip` từng hai hàng. R42 kiểm khóa cuối của từng trang trước phải bằng mốc truyền cho trang kế. Phép kiểm giữ chung snapshot để tách lỗi thứ tự khỏi thay đổi dữ liệu. Khi chạy qua gateway, mỗi lệnh chỉ đọc có giao dịch riêng. Không suy ra tính ổn định giữa hai lần đọc nếu dữ liệu bị sửa đồng thời.

Mục tiêu qua TDS trên mỗi client là 140 + 32 = 172 ca, 288 + 52 = 340 hàng, 35 + 8 = 43 tập rỗng. Ba client cần đạt 126 tổ hợp, 516 lần đọc. Giữ riêng 16 lần CTE của G9.5 và các trang kiểm bổ sung.

## Tái hiện

Từ gốc repo, dùng Python 3.11 trở lên và Docker cục bộ đã có image `postgres:17-bookworm` phiên bản 17.12.

```bash
python3 -B docs/g9.6/recheck.py
```

Trình kiểm xác minh SHA-256 `e2c32ac85f2bf53a3a4b6df6c8cd3a111208ada50a3485769b17e51c6fe6c4a2` của [cases.json](cases.json) và năm bộ ca cũ trước khi tạo PG tạm. [Bộ dựng PG](../../tests/smoke.py) dùng `--pull=never`, chỉ công bố cổng trên loopback và xóa container sau khi kiểm. Khi đọc từ psql, dùng ký hiệu NULL tường minh để không mất hàng một cột ở R40. Dòng cuối dự kiến là `PASS 32 cases, 52 rows, 8 empty, 31 extra pages`.
