// Import the coverage report - Purpose: One of the two report kinds
use crate::coverage::CoverageReport;
// Import the population report - Purpose: The other report kind
use crate::population::PopulationReport;

// Define a function called report_writer_clean with text - Purpose: Control characters must not disturb a terminal
pub fn report_writer_clean(text: &str) -> String {
    // Replace control and direction characters with their escape form - Purpose: Printable output only
    text.chars().map(|character| if character.is_control() || matches!(character, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') { character.escape_unicode().to_string() } else { character.to_string() }).collect()
}

// Define a function called report_writer_table with rows of text - Purpose: Line up the columns of a text table
fn report_writer_table(rows: &[Vec<String>]) -> String {
    // Find the widest cell in each column - Purpose: Set the padding, capped so one long name cannot blow up the output
    let widths: Vec<usize> = (0..rows[0].len()).map(|index| rows.iter().map(|row| row[index].chars().count()).max().unwrap_or(0).min(80)).collect();
    // Build each line - Purpose: Pad and join, without trailing spaces
    rows.iter().map(|row| row.iter().zip(&widths).map(|(cell, width)| format!("{cell:<width$}")).collect::<Vec<_>>().join("  ").trim_end().to_string() + "\n").collect()
}

// Define a function called report_writer_coverage_text with a report, hashes and a flag - Purpose: Human readable coverage output
pub fn report_writer_coverage_text(report: &CoverageReport, schema_digest: &str, policy_digest: &str, with_table: bool) -> String {
    // Start with the hashes - Purpose: Stale files can be spotted
    let mut text = format!("schema_sha256: {schema_digest}\npolicy_sha256: {policy_digest}\n");
    // Conditional block: the table view - Purpose: Only the table command shows every row
    if with_table {
        // Start the rows with headings - Purpose: Name each column of the table
        let mut rows = vec![["column", "type", "class", "sensitive", "technique", "zone", "status"].map(String::from).to_vec()];
        // Loop over the report rows - Purpose: One line per column
        for row in &report.columns {
            // Name the flag - Purpose: Empty when unclassified
            let sensitive = match row.sensitive { Some(true) => "yes", Some(false) => "no", None => "" };
            // Collect the cells - Purpose: Table order
            let cells = [&row.column, &row.type_name, &row.class, sensitive, &row.technique, &row.zone, row.status];
            // Keep the cleaned cells - Purpose: Dashes mark empty cells
            rows.push(cells.iter().map(|cell| if cell.is_empty() { "-".to_string() } else { report_writer_clean(cell) }).collect());
        }
        // Append the table - Purpose: Aligned
        text.push_str(&report_writer_table(&rows));
    }
    // Loop over the findings - Purpose: One line each
    for finding in &report.findings {
        // Append the finding - Purpose: Code, column and reason
        text.push_str(&format!("finding {}: {}: {}\n", finding.code, report_writer_clean(&finding.column), finding.message));
    }
    // Loop over the warnings - Purpose: One line each
    for warning in &report.warnings {
        // Append the warning - Purpose: Cleaned
        text.push_str(&format!("warning: {}\n", report_writer_clean(warning)));
    }
    // Append the summary - Purpose: Counts and verdict
    text.push_str(&format!("columns: {}, findings: {}, warnings: {}, verdict: {}\n", report.columns.len(), report.findings.len(), report.warnings.len(), if report.findings.is_empty() { "passed" } else { "failed" }));
    // Return the text - Purpose: Done
    text
}

// Define a function called report_writer_population_text with a report and hashes - Purpose: Human readable population output
pub fn report_writer_population_text(report: &PopulationReport, data_digest: &str, rules_digest: &str) -> String {
    // Start with the hashes - Purpose: Stale files can be spotted
    let mut text = format!("data_sha256: {data_digest}\nrules_sha256: {rules_digest}\ntotal_rows: {}\n", report.total_rows);
    // Start the rows with headings - Purpose: Name each column of the table
    let mut rows = vec![["dimension", "group", "count", "percent", "status"].map(String::from).to_vec()];
    // Loop over the groups - Purpose: One line each
    for group in &report.groups {
        // Keep the cleaned cells - Purpose: Names come from the rules file
        rows.push(vec![report_writer_clean(&group.dimension), report_writer_clean(&group.group), group.count.to_string(), group.percent.clone(), group.status.to_string()]);
    }
    // Append the table - Purpose: Aligned
    text.push_str(&report_writer_table(&rows));
    // Loop over the findings - Purpose: One line each
    for finding in &report.findings {
        // Append the finding - Purpose: Code and place
        text.push_str(&format!("finding {}: {} {}\n", finding.code, report_writer_clean(&finding.dimension), report_writer_clean(&finding.group)));
    }
    // Append the summary - Purpose: Verdict
    text.push_str(&format!("findings: {}, verdict: {}\n", report.findings.len(), if report.findings.is_empty() { "passed" } else { "failed" }));
    // Return the text - Purpose: Done
    text
}
