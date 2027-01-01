CREATE DATABASE IF NOT EXISTS rowbeacon_test CHARACTER SET utf8mb4;
CREATE DATABASE IF NOT EXISTS rowbeacon_reference CHARACTER SET utf8mb4;
USE rowbeacon_reference;
CREATE TABLE regions (id INT PRIMARY KEY, name VARCHAR(80) NOT NULL);
INSERT INTO regions VALUES (1, 'Fixture region');

USE rowbeacon_test;
CREATE TABLE customers (
    tenant INT NOT NULL,
    id BIGINT UNSIGNED NOT NULL,
    name VARCHAR(80) NOT NULL,
    region_id INT,
    PRIMARY KEY (tenant, id),
    UNIQUE (tenant, name),
    FOREIGN KEY (region_id) REFERENCES rowbeacon_reference.regions(id)
);
CREATE TABLE products (id INT PRIMARY KEY, name VARCHAR(80) NOT NULL);
CREATE TABLE orders (
    id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY,
    tenant INT NOT NULL,
    customer_id BIGINT UNSIGNED NOT NULL,
    parent_id BIGINT,
    amount DECIMAL(30,5) NOT NULL,
    document JSON,
    payload BLOB,
    duration TIME(6),
    moment TIMESTAMP(6) NULL,
    subtotal DECIMAL(30,5) GENERATED ALWAYS AS (amount * 2) STORED,
    FOREIGN KEY (tenant, customer_id) REFERENCES customers(tenant, id),
    FOREIGN KEY (parent_id) REFERENCES orders(id)
);
CREATE TABLE order_products (
    order_id BIGINT NOT NULL,
    product_id INT NOT NULL,
    PRIMARY KEY (order_id, product_id),
    FOREIGN KEY (order_id) REFERENCES orders(id),
    FOREIGN KEY (product_id) REFERENCES products(id)
);
CREATE TABLE invoices (id BIGINT PRIMARY KEY, order_id BIGINT REFERENCES orders(id));
CREATE TABLE payments (id BIGINT PRIMARY KEY, invoice_id BIGINT REFERENCES invoices(id));
CREATE TABLE transactions (id BIGINT PRIMARY KEY, payment_id BIGINT REFERENCES payments(id));
CREATE TABLE keyless (item VARCHAR(80));
CREATE TABLE `order café` (`column name` INT PRIMARY KEY, `a``b` VARCHAR(30));
INSERT INTO `order café` VALUES (1, 'first');
CREATE VIEW order_totals AS SELECT id, amount FROM orders;
INSERT INTO customers VALUES (1, 18446744073709551615, 'Precision fixture', 1);
INSERT INTO orders (tenant, customer_id, amount, document, payload, duration, moment)
VALUES (1, 18446744073709551615, 9007199254740993000000.00123,
    JSON_OBJECT('large', 9007199254740993), X'00FF02', '-35:49:25.123456', '2025-01-02 03:04:05.123456'),
    (1, 18446744073709551615, 0, CAST('null' AS JSON), X'', NULL, NULL),
    (1, 18446744073709551615, 1, NULL, NULL, NULL, NULL);
CREATE TABLE paging_fixture (id INT PRIMARY KEY, bucket INT NOT NULL);
SET SESSION cte_max_recursion_depth = 1200;
INSERT INTO paging_fixture
WITH RECURSIVE n AS (SELECT 1 AS id UNION ALL SELECT id+1 FROM n WHERE id < 1100)
SELECT id, id % 10 FROM n;
CREATE USER IF NOT EXISTS 'rowbeacon_reader'@'%' IDENTIFIED BY 'rowbeacon_reader';
GRANT SELECT ON rowbeacon_test.* TO 'rowbeacon_reader'@'%';
GRANT SELECT ON rowbeacon_reference.* TO 'rowbeacon_reader'@'%';
GRANT SELECT ON rowbeacon_reference.* TO 'rowbeacon_test'@'%';
