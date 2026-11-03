import Charts
import SwiftUI

/// Stacked bars of applied / interviewed / rejected events per day, with a hover readout and a clickable legend.
struct ApplicationsChart: View {
    let buckets: [DayBucket]
    /// Series the legend leaves visible (at least one).
    @Binding var shown: Set<ApplicationEvent>

    @State private var hovered: Date?

    private var visible: [ApplicationEvent] { ApplicationEvent.allCases.filter { shown.contains($0) } }

    var body: some View {
        VStack(alignment: .leading, spacing: Spacing.s) {
            HStack {
                Text("Activity per day").font(TypeScale.section)
                Spacer()
                legend
            }
            chart
                .frame(height: 220)
            Text("A position counts on the day it was applied to, the day it moved to interviewed and the day it "
                + "was rejected. Click a legend entry to hide a series.")
                .font(TypeScale.caption)
                .foregroundStyle(SemanticColor.textSecondary)
        }
        .padding(Spacing.l)
        .background(SemanticColor.surface, in: RoundedRectangle(cornerRadius: Radius.panel))
    }

    private var chart: some View {
        Chart {
            ForEach(buckets) { bucket in
                ForEach(visible) { event in
                    let n = bucket.count(event)
                    if n > 0 {
                        BarMark(x: .value("Day", bucket.day, unit: .day), y: .value("Events", n))
                            .foregroundStyle(by: .value("Event", event.label))
                            .cornerRadius(2)
                            .opacity(hoveredKey == nil || hoveredKey == bucket.key ? 1 : 0.55)
                    }
                }
            }
            if let bucket = hoveredBucket {
                RuleMark(x: .value("Day", bucket.day, unit: .day))
                    .foregroundStyle(.clear)
                    .annotation(position: .top, alignment: .center, spacing: 0,
                                overflowResolution: .init(x: .fit(to: .chart), y: .disabled)) {
                        tooltip(bucket)
                    }
            }
        }
        .chartForegroundStyleScale(domain: ApplicationEvent.allCases.map(\.label),
                                   range: ApplicationEvent.allCases.map(Self.color))
        .chartLegend(.hidden)
        .chartXScale(domain: xDomain)
        .chartYAxis {
            AxisMarks(position: .leading, values: .automatic(desiredCount: 4)) { _ in
                AxisGridLine().foregroundStyle(SemanticColor.separator)
                AxisValueLabel().foregroundStyle(SemanticColor.textSecondary)
            }
        }
        .chartXAxis {
            AxisMarks(values: .automatic(desiredCount: 8)) { _ in
                AxisValueLabel(format: .dateTime.day().month(.abbreviated))
                    .foregroundStyle(SemanticColor.textSecondary)
            }
        }
        .chartXSelection(value: $hovered)
        .accessibilityLabel("Applications per day")
        .accessibilityValue(summary)
    }

    /// The whole range, empty days included (Swift Charts would otherwise shrink it to the days with events).
    private var xDomain: ClosedRange<Date> {
        guard let first = buckets.first?.day, let last = buckets.last?.day else { return Date.now...Date.now }
        let end = Calendar.current.date(byAdding: .day, value: 1, to: last) ?? last
        return first...end
    }

    private var hoveredKey: String? { hoveredBucket?.key }

    private var hoveredBucket: DayBucket? {
        guard let hovered else { return nil }
        let key = DateFormatting.dayString(hovered)
        return buckets.first { $0.key == key }
    }

    private var summary: String {
        ApplicationEvent.allCases.map { e in "\(buckets.reduce(0) { $0 + $1.count(e) }) \(e.label.lowercased())" }
            .joined(separator: ", ")
    }

    private func tooltip(_ bucket: DayBucket) -> some View {
        VStack(alignment: .leading, spacing: Spacing.xxs) {
            Text(bucket.day.formatted(.dateTime.weekday(.abbreviated).day().month(.abbreviated)))
                .font(TypeScale.caption.weight(.semibold))
            ForEach(visible) { event in
                HStack(spacing: Spacing.xs) {
                    RoundedRectangle(cornerRadius: 2).fill(Self.color(event)).frame(width: 8, height: 8)
                    Text("\(bucket.count(event)) \(event.label.lowercased())").font(TypeScale.caption)
                }
            }
        }
        .padding(.horizontal, Spacing.s)
        .padding(.vertical, Spacing.xs)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: Radius.card))
        .overlay(RoundedRectangle(cornerRadius: Radius.card).strokeBorder(SemanticColor.separator))
    }

    private var legend: some View {
        HStack(spacing: Spacing.s) {
            ForEach(ApplicationEvent.allCases) { event in
                let on = shown.contains(event)
                Button {
                    if on, shown.count > 1 { shown.remove(event) } else { shown.insert(event) }
                } label: {
                    HStack(spacing: Spacing.xs) {
                        RoundedRectangle(cornerRadius: 2)
                            .fill(on ? Self.color(event) : SemanticColor.textTertiary)
                            .frame(width: 9, height: 9)
                        Text(event.label).font(TypeScale.caption)
                            .foregroundStyle(on ? SemanticColor.textPrimary : SemanticColor.textTertiary)
                    }
                }
                .buttonStyle(.borderless)
                .help(on ? "Hide \(event.label.lowercased())" : "Show \(event.label.lowercased())")
                .accessibilityAddTraits(on ? .isSelected : [])
            }
        }
    }

    /// Colours of the old view: applied in the accent colour, interviewed amber, rejected red.
    static func color(_ event: ApplicationEvent) -> Color {
        switch event {
        case .applied: SemanticColor.accent
        case .interviewed: StatusTone.attention.foreground
        case .rejected: StatusTone.negative.foreground
        }
    }
}

#Preview {
    struct Host: View {
        @State var shown = Set(ApplicationEvent.allCases)
        var body: some View {
            let rows = [
                ApplicationRow(id: 1, title: "A", companyName: "X", status: "applied",
                               appliedAt: DateFormatting.dayString(.now.addingTimeInterval(-86_400 * 3)),
                               interviewedAt: nil, rejectedAt: nil),
                ApplicationRow(id: 2, title: "B", companyName: "Y", status: "rejected",
                               appliedAt: DateFormatting.dayString(.now.addingTimeInterval(-86_400 * 10)),
                               interviewedAt: nil, rejectedAt: DateFormatting.dayString(.now)),
            ]
            ApplicationsChart(buckets: ApplicationsBucketing.buckets(rows, range: .days30), shown: $shown)
                .padding()
                .frame(width: 720)
        }
    }
    return Host()
}
