# Entity relationship diagrams

1. Connect to PostgreSQL or MySQL and open **ERD** in the Workspace sidebar.
2. Choose the database and **Capture schema**. Select **All schemas** to capture accessible user schemas in that database.
3. Select **Generate ERD**. The diagram appears with the time its catalog metadata was captured.

In **Data Explorer**, use **View schema ERD** for the current scope. Open the tables you want to compare and select **Diagram open tables** to capture their declared links. Select a table tab and choose **Diagram related tables** to include its immediate incoming and outgoing relationships.

A new diagram opens at a readable zoom. Use **Fit to view** for an overview or zoom in to see column previews and relationship endpoints. **View schema** filters the current graph. **Find a table** searches across the capture, including tables outside the view filter. Select a result to center it and open its details. **Focus on this table** shows its immediate neighbors. **Show full diagram** restores the previous view filter.

Drag a table or use the arrow keys while the table has keyboard focus. **Auto-layout** arranges the captured tables again. Use the minimap or pan the canvas to move around the diagram.

The inspector lists all captured columns and keys and displays foreign-key pairs in constraint order. Compact canvas tables prioritize connected columns. Use **Expand canvas columns** in the inspector to expose the remaining rows on the canvas. Cross-schema endpoints outside the capture scope retain their names and any known foreign-key pairs. **Open table details** opens Data Explorer on its Structure tab. Select the Data tab when you want to preview records.

## Snapshots and exports

Select **Save snapshot** and enter a name. The snapshot keeps the captured metadata, view filter, layout, and viewport. Open it from **Snapshots** on the same workspace and connection, including when the server is disconnected. Use **Refresh snapshot from database** to read current metadata using the saved scope. Save again to update the named snapshot.

Open **Export**, choose SVG, PNG, PDF, JSON, or Mermaid, and select **Export diagram**. SVG, PNG, and PDF use a compact diagram view. JSON retains all captured column and key metadata for visible tables and structured relationships. Mermaid contains visible tables and named relationships. Exports carry their source profile identifier, database and schema scope, engine, and capture time.

In the inspector, select **Choose investigation**, select an active investigation on the same connection, then choose **Capture as evidence**. The Evidence Library stores an immutable copy of the visible schema graph with its own provenance, integrity hash, and evidence reference. Repeat capture after refreshing to retain a new revision.

## Scope and limits

PostgreSQL and MySQL expose schema diagrams. MySQL captures the selected database and visible cross-database foreign-key endpoints. MySQL cardinality is reported as unknown. The graph uses read-only catalog metadata and captures no row values, connection URLs, or credentials. Named snapshots stay in local workspace storage and are available on the machine that created them.

A capture can include up to 500 tables and referenced endpoints, 20,000 columns, and 5,000 constraints. Select a smaller schema when a capture exceeds those limits. PostgreSQL relationships come from declared constraints. Visual styles also support inferred, user-defined, and unknown origins supplied by adapters. PostgreSQL reports source-to-target cardinality when the constraint metadata supports it.

The canvas uses React Flow for pan, zoom, and interactive table placement. The layout places connected tables near each other. At overview zoom, the canvas draws compact table names and groups relationship paths by origin. Select an overview table to zoom in. Selecting a point on the minimap recenters the canvas. The inspector retains the exact column pairs at any zoom. [React Flow accessibility documentation](https://reactflow.dev/learn/advanced-use/accessibility)
