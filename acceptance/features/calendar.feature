Feature: Family calendar
  Everyone can read event details without leaving the dashboard.

  Scenario: Check where to go for a lesson
    Given I am viewing Today on a portrait display
    When I tap a "Piano lesson" event
    Then its details show "Music studio" and "Bring the new sheet music."
    When I close the event details
    Then I should be back in Month view

  Scenario: See the whole month on a smaller portrait screen
    Given I am viewing Today on a portrait display
    When I resize to a compact portrait display
    Then the first and last dates in the grid are visible without scrolling

  Scenario: Read a timed event alongside navigation on a short screen
    Given it is April 1 at 02:30 UTC in 2026
    And I am viewing Today on a landscape display
    When I resize to a short landscape display
    And I select Day view
    And I tap a "Soccer practice" event
    Then its details show "East field" and "Remember water bottles and shin guards."
    When I close the event details
    Then the dashboard header and navigation are still in view

  Scenario: Return to a date opened from Week after visiting Whiteboard
    Given it is April 1 at 02:30 UTC in 2026
    And I am viewing Today on a landscape display
    When I select Week view
    And I tap the date "April 3, 2026"
    And I open Whiteboard
    Then I should see Whiteboard
    When I go back in the browser
    Then I should be back in Day view
    And the calendar heading is "April 3, 2026"

  Scenario: A pinned time zone changes the clock and calendar together
    Given it is April 1 at 02:30 UTC in 2026
    And I am viewing Today on a portrait display
    When I pin the time zone to Honolulu
    Then the clock shows 4:30 PM on March 31 and the calendar shows March 2026

  Scenario: Open event details follow a time zone change in another tab
    Given it is April 1 at 02:30 UTC in 2026
    And I am viewing Today on a portrait display
    When I tap a "Piano lesson" event
    Then the open lesson starts at "9:00 PM"
    When I pin the time zone to Honolulu in another tab
    Then the open lesson starts at "11:00 AM"

  Scenario: Refresh feedback leaves the view controls available
    Given I am viewing Today on a landscape display
    When I refresh the sample calendar
    And I select Week view
    Then I should be in Week view
